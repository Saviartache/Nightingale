mod bank;
pub(super) mod buffer;

pub(super) use bank::Bank;
pub(super) use buffer::complete;

use super::{http::Remote, worker::Interrupt};
use crate::core::{Chunk, Segments};
use std::io::{self, Read, Seek, SeekFrom};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;

#[cfg(test)]
#[path = "../../../tests/core/engine/segments.rs"]
mod tests;

const READ_TIMEOUT: Duration = Duration::from_secs(30);
const READ_AHEAD: usize = 64 * 1024;

struct Pending<T>(tokio::task::JoinHandle<Result<T, String>>);

impl<T> Drop for Pending<T> {
    fn drop(&mut self) {
        self.0.abort();
    }
}

async fn fetch(
    source: &Segments,
    length: u64,
    position: u64,
    timeout: Duration,
) -> Result<(Chunk, usize), String> {
    let chunk = tokio::time::timeout(timeout, source.read(position))
        .await
        .map_err(|_| "Истекло время ожидания аудиоданных")??;
    let start = chunk
        .index(position, length)
        .ok_or("Неверные границы фрагмента аудиозаписи")?;
    Ok((chunk, start))
}

async fn check(remote: &Remote, source: &Segments) -> Result<(), String> {
    let provider = source.0.provider();
    let url = source.0.url();
    if complete(source) {
        remote.validate(provider, url)?;
    } else {
        remote.checked(provider, url).await?;
    }
    Ok(())
}

pub(super) async fn preload(remote: &Remote, source: &Segments) -> Result<(), String> {
    check(remote, source).await?;
    if buffer::supported(source) {
        return buffer::fill(source).await;
    }
    let length = source.0.size();
    if length != 0 {
        fetch(source, length, 0, Duration::from_secs(12)).await?;
    }
    Ok(())
}

pub(super) struct Reader {
    source: Segments,
    interrupt: Interrupt,
    failed: Arc<AtomicBool>,
    length: u64,
    position: u64,
    last: Option<Chunk>,
    pending: Option<Pending<(Chunk, usize)>>,
    preload: Option<Pending<()>>,
}

impl Reader {
    pub fn open(
        remote: &Remote,
        mut interrupt: Interrupt,
        source: &Segments,
        failed: Arc<AtomicBool>,
    ) -> Result<Self, String> {
        interrupt.wait(check(remote, source))??;
        Ok(Self {
            source: source.clone(),
            interrupt,
            failed,
            length: source.0.size(),
            position: 0,
            last: None,
            pending: None,
            preload: None,
        })
    }

    pub fn byte_len(&self) -> u64 {
        self.length
    }

    // Surface network errors before the decoder maps them to an unknown format.
    pub fn prime(&mut self) -> Result<(), String> {
        self.last = Some(self.next_chunk()?.0);
        if buffer::supported(&self.source) && !complete(&self.source) {
            let source = self.source.clone();
            let load = async move { buffer::fill(&source).await };
            self.preload = Some(Pending(self.interrupt.runtime.spawn(load)));
        }
        Ok(())
    }

    fn next_chunk(&mut self) -> Result<(Chunk, usize), String> {
        if let Some(mut pending) = self.pending.take() {
            return self
                .interrupt
                .wait(&mut pending.0)?
                .map_err(|_| "Сбой предзагрузки аудиоданных")?;
        }
        let request = fetch(&self.source, self.length, self.position, READ_TIMEOUT);
        self.interrupt.wait(request)?
    }

    fn read_ahead(&mut self, next: u64) {
        // A failed speculative transfer falls back to on-demand range reads.
        if self.pending.is_some()
            || next >= self.length
            || self
                .preload
                .as_ref()
                .is_some_and(|job| !job.0.is_finished())
            || complete(&self.source)
        {
            return;
        }
        let source = self.source.clone();
        let length = self.length;
        let load = async move { fetch(&source, length, next, READ_TIMEOUT).await };
        self.pending = Some(Pending(self.interrupt.runtime.spawn(load)));
    }
}

impl Read for Reader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() || self.position == self.length {
            return Ok(0);
        }
        let cached = self
            .last
            .as_ref()
            .and_then(|chunk| chunk.index(self.position, self.length));
        let start = match cached {
            Some(start) => start,
            None => {
                let (next, start) = self
                    .next_chunk()
                    .inspect_err(|_| self.failed.store(true, Ordering::Relaxed))
                    .map_err(io::Error::other)?;
                self.last = Some(next);
                start
            }
        };
        let chunk = self.last.as_ref().ok_or(io::ErrorKind::InvalidData)?;
        let bytes = &chunk.data[start..];
        let count = buf.len().min(bytes.len());
        buf[..count].copy_from_slice(&bytes[..count]);
        self.position += count as u64;
        let left = bytes.len() - count;
        if chunk.data.len() >= 2 * READ_AHEAD && left <= READ_AHEAD {
            self.read_ahead(self.position + left as u64);
        }
        Ok(count)
    }
}

impl Seek for Reader {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        let position = match from {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::Current(n) => self.position.checked_add_signed(n),
            SeekFrom::End(n) => self.length.checked_add_signed(n),
        }
        .filter(|&n| n <= self.length)
        .ok_or(io::ErrorKind::InvalidInput)?;
        if self.position != position {
            self.pending = None;
            self.position = position;
        }
        Ok(position)
    }
}
