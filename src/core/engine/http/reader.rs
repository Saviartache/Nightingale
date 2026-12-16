use super::{
    Client, Clip, Interrupt, MIN_CAPTURE, Meta, Response, Slot, Staged, Transfer, header, network,
};
use std::io::{self, Read, Seek, SeekFrom};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

const SMALL_CLIP: u64 = 256 * 1024;
const RESUME_AHEAD: usize = 32 * 1024;

struct Continuation(tokio::task::JoinHandle<reqwest::Result<Response>>);

impl Drop for Continuation {
    fn drop(&mut self) {
        self.0.abort();
    }
}

pub(in crate::core::engine) struct HttpReader {
    interrupt: Interrupt,
    client: Client,
    slot: Slot,
    meta: Meta,
    response: Option<Response>,
    continuation: Option<Continuation>,
    prefix: Option<Arc<Vec<u8>>>,
    capture: Vec<u8>,
    position: u64,
    resume_after: u64,
    pending: Vec<u8>,
    offset: usize,
    failed: Arc<AtomicBool>,
}

impl HttpReader {
    pub(super) fn from_response(
        interrupt: Interrupt,
        client: Client,
        slot: Slot,
        stream: Staged,
        failed: Arc<AtomicBool>,
    ) -> Result<Self, String> {
        let meta = Meta::read(&stream.response)?;
        let mut reader = Self::new(interrupt, client, slot, meta, failed);
        reader.response = Some(stream.response);
        reader.pending = stream.pending;
        Ok(reader)
    }

    pub(super) fn cached(
        interrupt: Interrupt,
        client: Client,
        slot: Slot,
        clip: Clip,
        failed: Arc<AtomicBool>,
    ) -> Self {
        let mut reader = Self::new(interrupt, client, slot, clip.meta, failed);
        reader.prefix = Some(clip.bytes);
        reader
    }

    fn new(
        interrupt: Interrupt,
        client: Client,
        slot: Slot,
        meta: Meta,
        failed: Arc<AtomicBool>,
    ) -> Self {
        Self {
            interrupt,
            client,
            slot,
            meta,
            response: None,
            continuation: None,
            prefix: None,
            capture: Vec::new(),
            position: 0,
            resume_after: 1,
            pending: Vec::new(),
            offset: 0,
            failed,
        }
    }

    pub fn seekable_len(&self) -> Option<u64> {
        self.meta.length.filter(|_| self.meta.seekable)
    }

    fn recording(&self) -> Option<Clip> {
        let bytes = self.prefix.as_ref()?;
        (self.meta.length == Some(bytes.len() as u64)).then(|| Clip {
            meta: self.meta.clone(),
            bytes: bytes.clone(),
        })
    }

    pub(super) fn buffer(&mut self) -> Option<Arc<Transfer>> {
        let length = self.meta.recording_len()?;
        if self.prefix.is_some() {
            return self.recording().map(Transfer::cached);
        }
        if !self.pending.is_empty() {
            return None;
        }
        Some(Transfer::start(
            &self.interrupt.runtime,
            self.slot.clone(),
            self.response.take()?,
            self.meta.clone(),
            length,
        ))
    }

    pub fn small_clip(&mut self) -> io::Result<Option<io::Cursor<Clip>>> {
        if self.prefix.is_some() {
            return Ok(self.recording().map(io::Cursor::new));
        }
        let Some(length @ 1..=SMALL_CLIP) = self.meta.length else {
            return Ok(None);
        };
        let mut bytes = vec![0; length as usize];
        self.read_exact(&mut bytes)?;
        let clip = Clip {
            meta: self.meta.clone(),
            bytes: Arc::new(bytes),
        };
        if self.meta.target().is_some() {
            self.slot.save(clip.clone());
        }
        Ok(Some(io::Cursor::new(clip)))
    }

    fn fill(&mut self) -> io::Result<bool> {
        if self.response.is_none() {
            self.change_range(self.position)?;
        }
        match self.read_chunk() {
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::ConnectionAborted | io::ErrorKind::UnexpectedEof
                ) && self.meta.resumable()
                    && self.position >= self.resume_after =>
            {
                // A new recovery requires substantial progress, even after a short 206.
                self.resume_after = self.position.saturating_add(SMALL_CLIP);
                self.response = None;
                self.interrupt
                    .wait(async { tokio::time::sleep(std::time::Duration::from_millis(150)).await })
                    .map_err(io::Error::other)?;
                self.change_range(self.position)?;
                self.read_chunk()
            }
            result => result,
        }
    }

    fn read_chunk(&mut self) -> io::Result<bool> {
        let response = self.response.as_mut().ok_or(io::ErrorKind::NotConnected)?;
        loop {
            let chunk = self
                .interrupt
                .wait(response.chunk())
                .map_err(io::Error::other)?
                .map_err(|_| io::ErrorKind::ConnectionAborted)?;
            let Some(bytes) = chunk else {
                if self.meta.length.is_some_and(|len| self.position != len) {
                    return Err(io::ErrorKind::UnexpectedEof.into());
                }
                return Ok(false);
            };
            if !bytes.is_empty() {
                if self
                    .meta
                    .length
                    .is_some_and(|len| bytes.len() as u64 > len - self.position)
                {
                    return Err(io::ErrorKind::InvalidData.into());
                }
                self.offset = 0;
                self.pending.clear();
                self.pending.extend_from_slice(&bytes);
                return Ok(true);
            }
        }
    }

    fn range(&self, start: u64) -> reqwest::RequestBuilder {
        let mut request = self
            .client
            .get(self.slot.url().clone())
            .header(header::ACCEPT_ENCODING, "identity")
            .header(header::RANGE, format!("bytes={start}-"));
        if let Some(tag) = &self.meta.validator {
            request = request.header(header::IF_RANGE, tag.clone());
        }
        request
    }

    fn change_range(&mut self, start: u64) -> io::Result<()> {
        let length = self.seekable_len().ok_or(io::ErrorKind::Unsupported)?;
        let response = if let Some(mut pending) = self.continuation.take() {
            self.interrupt
                .wait(&mut pending.0)
                .map_err(io::Error::other)?
                .map_err(|_| io::Error::other("Прервана докачка потока"))?
        } else {
            self.interrupt
                .wait(network::get(self.range(start)))
                .map_err(io::Error::other)?
        }
        .map_err(|_| io::Error::other("Не удалось перемотать поток"))?;
        if response.url() != self.slot.url() || !self.meta.valid_range(&response, start, length) {
            self.slot.forget();
            return Err(io::ErrorKind::InvalidData.into());
        }
        self.response = Some(response);
        Ok(())
    }

    fn capture(&mut self, bytes: &[u8]) {
        if self.prefix.is_some() || self.position != self.capture.len() as u64 {
            return;
        }
        if let Some(target) = self.meta.target().filter(|n| *n > SMALL_CLIP as usize)
            && self.capture.len() < target
        {
            if self.capture.is_empty() {
                self.capture.reserve_exact(target);
            }
            let n = bytes.len().min(target - self.capture.len());
            self.capture.extend_from_slice(&bytes[..n]);
            if self.capture.len() == target {
                self.publish_capture();
            }
        }
    }

    fn publish_capture(&mut self) {
        let bytes = Arc::new(std::mem::take(&mut self.capture));
        self.slot.save(Clip {
            meta: self.meta.clone(),
            bytes: bytes.clone(),
        });
        self.prefix = Some(bytes);
    }
}

impl Read for HttpReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() || self.meta.length == Some(self.position) {
            return Ok(0);
        }
        if let Some(prefix) = &self.prefix
            && self.position < prefix.len() as u64
        {
            let bytes = &prefix[self.position as usize..];
            let len = buf.len().min(bytes.len());
            buf[..len].copy_from_slice(&bytes[..len]);
            self.position += len as u64;
            // Hide connection latency behind the last buffered frames, without
            // idling a socket for the entire duration of the cached prefix.
            if bytes.len() - len <= RESUME_AHEAD
                && self.continuation.is_none()
                && self.meta.length.is_some_and(|n| n > prefix.len() as u64)
            {
                let request = self.range(prefix.len() as u64);
                self.continuation = Some(Continuation(
                    self.interrupt.runtime.spawn(network::get(request)),
                ));
            }
            return Ok(len);
        }
        if self.offset == self.pending.len()
            && !self
                .fill()
                .inspect_err(|_| self.failed.store(true, Ordering::Relaxed))?
        {
            return Ok(0);
        }
        let len = buf.len().min(self.pending.len() - self.offset);
        buf[..len].copy_from_slice(&self.pending[self.offset..self.offset + len]);
        self.capture(&buf[..len]);
        self.offset += len;
        self.position += len as u64;
        Ok(len)
    }
}

impl Seek for HttpReader {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        let next = match from {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::Current(n) => self.position.checked_add_signed(n),
            SeekFrom::End(n) => self.meta.length.and_then(|len| len.checked_add_signed(n)),
        }
        .ok_or(io::ErrorKind::InvalidInput)?;
        if self.position != next {
            let len = self.seekable_len().ok_or(io::ErrorKind::Unsupported)?;
            if next > len {
                return Err(io::ErrorKind::InvalidInput.into());
            }
            self.continuation = None;
            if next == len || self.prefix.as_ref().is_some_and(|p| next < p.len() as u64) {
                self.response = None;
            } else {
                self.change_range(next)?;
            }
            self.offset = 0;
            self.pending.clear();
            self.position = next;
        }
        Ok(next)
    }
}

impl Drop for HttpReader {
    fn drop(&mut self) {
        // Even a manually skipped track is replayable once its initial bytes
        // are available, provided a resumed transfer can verify the same object.
        if self.capture.len() >= MIN_CAPTURE && self.meta.resumable() {
            self.publish_capture();
        }
    }
}
