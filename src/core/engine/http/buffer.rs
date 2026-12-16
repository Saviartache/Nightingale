use super::{AudioInput, Client, Clip, Interrupt, Meta, Response, Slot, network};
use std::io::{self, Read, Seek, SeekFrom};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use tokio::{runtime::Handle, sync::watch, task::JoinHandle};

enum Body {
    Loading(Vec<u8>),
    Complete(Clip),
}

impl Body {
    fn bytes(&self) -> &[u8] {
        match self {
            Self::Loading(bytes) => bytes,
            Self::Complete(clip) => clip.as_ref(),
        }
    }
}

pub(super) struct Transfer {
    body: watch::Receiver<Body>,
    length: usize,
    task: Option<JoinHandle<()>>,
}

impl Drop for Transfer {
    fn drop(&mut self) {
        if let Some(task) = &self.task {
            task.abort();
        }
    }
}

impl Transfer {
    pub fn start(
        runtime: &Handle,
        client: Client,
        slot: Slot,
        response: Response,
        meta: Meta,
        length: usize,
    ) -> Arc<Self> {
        let (sender, body) = watch::channel(Body::Loading(Vec::with_capacity(length)));
        let task = runtime.spawn(receive(sender, client, slot, response, meta, length));
        Arc::new(Self {
            body,
            length,
            task: Some(task),
        })
    }

    pub fn cached(clip: Clip) -> Arc<Self> {
        let length = clip.bytes.len();
        let (_, body) = watch::channel(Body::Complete(clip));
        Arc::new(Self {
            body,
            length,
            task: None,
        })
    }

    pub async fn finished(&self) -> Result<(), String> {
        self.body
            .clone()
            .wait_for(|body| matches!(body, Body::Complete(_)))
            .await
            .map(|_| ())
            .map_err(|_| "Неполная аудиозапись".into())
    }
}

// Only the producer appends. Closing the channel on a truncated response
// leaves the received bytes playable, without publishing an incomplete clip.
async fn receive(
    sender: watch::Sender<Body>,
    client: Client,
    slot: Slot,
    mut response: Response,
    meta: Meta,
    length: usize,
) {
    let mut remaining = length;
    let mut resume_after = 1;
    let mut retries = 0;
    loop {
        let Ok(Some(chunk)) = response.chunk().await else {
            let start = length - remaining;
            if !meta.resumable() || start < resume_after || retries >= 3 {
                return;
            }
            retries += 1;
            resume_after = start + 256 * 1024;
            tokio::time::sleep(std::time::Duration::from_millis(150 * retries)).await;
            let request = meta.range(&client, slot.url(), start as u64);
            let Ok(tail) = network::get(request).await else {
                return;
            };
            if tail.url() != slot.url() || !meta.valid_range(&tail, start as u64, length as u64) {
                return;
            }
            response = tail;
            continue;
        };
        let Some(left) = remaining.checked_sub(chunk.len()) else {
            return;
        };
        remaining = left;
        sender.send_modify(|body| {
            let Body::Loading(bytes) = body else {
                return;
            };
            bytes.extend_from_slice(&chunk);
            if remaining == 0 {
                let clip = Clip {
                    meta: meta.clone(),
                    bytes: Arc::new(std::mem::take(bytes)),
                };
                slot.save(clip.clone());
                *body = Body::Complete(clip);
            }
        });
        if remaining == 0 {
            return;
        }
    }
}

/// Shared by consecutive decoder revisions for the same recording.
#[derive(Clone, Default)]
pub(in crate::core::engine) struct Session(Arc<OnceLock<Arc<Transfer>>>);

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session").finish_non_exhaustive()
    }
}

impl Session {
    pub(super) fn attach(&self, transfer: Arc<Transfer>) {
        self.0.get_or_init(|| transfer);
    }

    pub fn attached(&self) -> bool {
        self.0.get().is_some()
    }

    pub fn complete(&self) -> bool {
        self.0
            .get()
            .is_some_and(|t| matches!(*t.body.borrow(), Body::Complete(_)))
    }

    pub fn clip(&self) -> Option<Clip> {
        match &*self.0.get()?.body.borrow() {
            Body::Complete(clip) => Some(clip.clone()),
            Body::Loading(_) => None,
        }
    }

    pub async fn finished(&self) -> Result<(), String> {
        self.0.get().ok_or("Запись недоступна")?.finished().await
    }

    pub(in crate::core::engine) fn input(
        &self,
        interrupt: Interrupt,
        failed: Arc<AtomicBool>,
    ) -> Option<AudioInput> {
        let transfer = self.0.get()?;
        let len = Some(transfer.length as u64);
        if let Some(clip) = self.clip() {
            return Some((Box::new(io::Cursor::new(clip)), len));
        }
        let reader = Reader {
            transfer: transfer.clone(),
            interrupt,
            failed,
            position: 0,
        };
        Some((Box::new(reader), len))
    }
}

struct Reader {
    transfer: Arc<Transfer>,
    interrupt: Interrupt,
    failed: Arc<AtomicBool>,
    position: usize,
}

impl Reader {
    fn length(&self) -> u64 {
        self.transfer.length as u64
    }
}

impl Read for Reader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() || self.position == self.transfer.length {
            return Ok(0);
        }
        let mut body = self.transfer.body.borrow();
        if body.bytes().len() <= self.position {
            drop(body);
            let mut rx = self.transfer.body.clone();
            self.interrupt
                .wait(rx.wait_for(|b| b.bytes().len() > self.position))
                .map_err(io::Error::other)?
                .map_err(|_| {
                    self.failed.store(true, Ordering::Relaxed);
                    io::ErrorKind::UnexpectedEof
                })?;
            body = self.transfer.body.borrow();
        }
        let available = &body.bytes()[self.position..];
        let count = buf.len().min(available.len());
        buf[..count].copy_from_slice(&available[..count]);
        self.position += count;
        Ok(count)
    }
}

impl Seek for Reader {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        let position = match from {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::Current(n) => (self.position as u64).checked_add_signed(n),
            SeekFrom::End(n) => self.length().checked_add_signed(n),
        }
        .filter(|&n| n <= self.length())
        .ok_or(io::ErrorKind::InvalidInput)?;
        self.position = position as usize;
        Ok(position)
    }
}
