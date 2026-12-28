mod bank;
pub(super) mod buffer;
mod index;
mod transfer;

pub(super) use bank::Bank;
pub(super) use buffer::complete;

use super::{http::Remote, interrupt::Interrupt};
use crate::core::{Chunk, SegmentError, Segments};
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

struct Pending<T, E = String>(tokio::task::JoinHandle<Result<T, E>>);

impl<T, E> Drop for Pending<T, E> {
    fn drop(&mut self) {
        self.0.abort();
    }
}

async fn fetch(
    source: &Segments,
    length: u64,
    position: u64,
    timeout: Duration,
) -> Result<(Chunk, usize), SegmentError> {
    // Buffered readers share the producer's retries. Only time out an actual transfer.
    let chunk = if source.0.provider() == "youtube" && source.0.buffered_bytes().is_some() {
        source.read(position).await?
    } else {
        transfer::attempt(source, position, timeout).await?
    };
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
    init: Option<index::Header>,
    last: Option<Chunk>,
    pending: Option<Pending<(Chunk, usize), SegmentError>>,
    preload: Option<Pending<()>>,
    cache_only: bool,
}

impl Reader {
    pub fn open(
        remote: &Remote,
        mut interrupt: Interrupt,
        source: &Segments,
        failed: Arc<AtomicBool>,
    ) -> Result<Self, String> {
        interrupt.wait(check(remote, source))??;
        Ok(Self::new(interrupt, source, failed, false))
    }

    pub fn preview(
        remote: &Remote,
        interrupt: Interrupt,
        source: &Segments,
        failed: Arc<AtomicBool>,
    ) -> Option<Self> {
        remote.validate(source.0.provider(), source.0.url()).ok()?;
        Some(Self::new(interrupt, source, failed, true))
    }

    fn new(
        interrupt: Interrupt,
        source: &Segments,
        failed: Arc<AtomicBool>,
        cache_only: bool,
    ) -> Self {
        Self {
            source: source.clone(),
            interrupt,
            failed,
            length: source.0.size(),
            position: 0,
            init: None,
            last: None,
            pending: None,
            preload: None,
            cache_only,
        }
    }

    pub fn byte_len(&self) -> u64 {
        self.length - self.init.as_ref().map_or(0, |init| init.skipped)
    }

    // Surface network errors before the decoder maps them to an unknown format.
    pub fn prime(&mut self, ms: u64) -> Result<Duration, String> {
        let prefix = self.next_chunk()?.0;
        let origin = self.resume(prefix, ms)?;
        if buffer::supported(&self.source) && !complete(&self.source) {
            let source = self.source.clone();
            let start = self.position;
            let load = async move { buffer::fill_from(&source, start).await };
            self.preload = Some(Pending(self.interrupt.runtime.spawn(load)));
        }
        Ok(origin)
    }

    fn resume(&mut self, prefix: Chunk, ms: u64) -> Result<Duration, String> {
        if ms != 0
            && self.source.0.duration_ms().is_some_and(|end| ms < end)
            && let Some(target) = index::target(&prefix.data, self.length, ms)
        {
            let (chunk, start) = match prefix.index(target.offset, self.length) {
                Some(i) => (prefix.clone(), i),
                None => self.request(target.offset)?,
            };
            if index::relocatable(&chunk.data[start..]) {
                self.position = target.offset;
                self.init = Some(target.header(prefix.data));
                self.last = Some(chunk);
                return Ok(target.origin);
            }
        }
        self.last = Some(prefix);
        Ok(Duration::ZERO)
    }

    fn next_chunk(&mut self) -> Result<(Chunk, usize), String> {
        if self.cache_only {
            let position = self.position;
            let read = self.source.0.buffered_chunk(position);
            let chunk = self
                .interrupt
                .wait(async { tokio::time::timeout(READ_TIMEOUT, read).await })?
                .ok()
                .flatten()
                .ok_or("Предпросмотр недоступен")?;
            let start = chunk
                .index(position, self.length)
                .ok_or("Некорректный блок аудио")?;
            return Ok((chunk, start));
        }
        self.request(self.position)
    }

    fn request(&mut self, position: u64) -> Result<(Chunk, usize), String> {
        let result = if let Some(mut pending) = self.pending.take() {
            self.interrupt
                .wait(&mut pending.0)?
                .map_err(|_| "Сбой предзагрузки аудиоданных")?
        } else {
            let request = fetch(&self.source, self.length, position, READ_TIMEOUT);
            self.interrupt.wait(request)?
        };
        result.map_err(|error| {
            let message = error.to_string();
            self.interrupt.segment_error.get_or_init(|| error);
            message
        })
    }

    fn read_ahead(&mut self, next: u64) {
        // Keep only one request ahead of the decoder if the full preload is unavailable.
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
        if let Some(init) = &mut self.init
            && init.data.limit() > 0
        {
            return init.data.read(buf);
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
        if !self.cache_only
            && (self.source.0.provider() == "youtube"
                || chunk.data.len() >= 32 * 1024 && left <= READ_AHEAD)
        {
            self.read_ahead(self.position + left as u64);
        }
        Ok(count)
    }
}

impl Seek for Reader {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        if self.init.is_some() {
            return Err(io::ErrorKind::Unsupported.into());
        }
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
