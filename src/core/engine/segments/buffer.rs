use super::{Remote, transfer};
use crate::core::{Chunk, SegmentError, SegmentSource, Segments};
use futures::future::BoxFuture;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use tokio::sync::{Mutex as AsyncMutex, Notify};

#[cfg(test)]
#[path = "../../../../tests/core/engine/segments/buffer.rs"]
mod tests;

const MAX_BYTES: u64 = super::super::MAX_RECORDING as u64;
const MAX_CHUNKS: usize = 4096;
const INVALID: &str = "Неверные границы фрагмента аудиозаписи";

pub(in crate::core::engine) fn eligible(source: &Segments) -> bool {
    (1..=MAX_BYTES).contains(&source.0.size())
}

pub(super) fn supported(source: &Segments) -> bool {
    eligible(source) && source.0.buffered_bytes().is_some()
}

pub(super) fn buffered(source: Segments, remote: &Remote) -> Segments {
    if source.0.buffered_bytes().is_some() {
        return source;
    }
    Segments(Arc::new(Buffered {
        remote: remote.clone(),
        fetch: AsyncMutex::new(source.clone()),
        source,
        chunks: Mutex::default(),
        bytes: AtomicU64::default(),
        arrived: Notify::new(),
    }))
}

pub(in crate::core::engine) fn complete(source: &Segments) -> bool {
    eligible(source) && source.0.buffered_bytes() == Some(source.0.size())
}

pub(super) async fn fill(source: &Segments) -> Result<(), String> {
    fill_from(source, 0).await
}

pub(super) async fn fill_from(source: &Segments, start: u64) -> Result<(), String> {
    let length = source.0.size();
    let mut position = start;
    let mut wrapped = false;
    for _ in 0..MAX_CHUNKS {
        if complete(source) || (wrapped && position >= start) {
            break;
        }
        let (chunk, _) = super::fetch(source, length, position, super::READ_TIMEOUT).await?;
        position = chunk.offset + chunk.data.len() as u64;
        if position == length {
            if wrapped || start == 0 {
                break;
            }
            wrapped = true;
            position = 0;
        }
    }
    if complete(source) {
        Ok(())
    } else {
        Err("Неполная аудиозапись".into())
    }
}

struct Buffered {
    source: Segments,
    chunks: Mutex<BTreeMap<u64, Chunk>>,
    bytes: AtomicU64,
    fetch: AsyncMutex<Segments>,
    remote: Remote,
    arrived: Notify,
}

impl Buffered {
    fn chunks(&self) -> MutexGuard<'_, BTreeMap<u64, Chunk>> {
        self.chunks.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn cached(&self, position: u64, size: u64) -> Option<Chunk> {
        let chunks = self.chunks();
        let (_, chunk) = chunks.range(..=position).next_back()?;
        chunk.index(position, size)?;
        Some(chunk.clone())
    }

    fn remember(&self, chunk: &Chunk) {
        // Disjoint, validated ranges retain at most the encoded size of the recording.
        let end = chunk.offset + chunk.data.len() as u64;
        let mut chunks = self.chunks();
        if chunks.len() >= MAX_CHUNKS {
            return;
        }
        if let Some((_, previous)) = chunks.range(..end).next_back()
            && previous.offset + previous.data.len() as u64 > chunk.offset
        {
            return;
        }
        chunks.insert(chunk.offset, chunk.clone());
        self.bytes
            .fetch_add(chunk.data.len() as u64, Ordering::Relaxed);
        drop(chunks);
        self.arrived.notify_waiters();
    }

    async fn read(&self, position: u64) -> Result<Chunk, SegmentError> {
        let size = self.size();
        if position >= size {
            return Err(INVALID.into());
        }
        // A large recording shares the current address but retains no extra chunks.
        if size > MAX_BYTES {
            let mut active = self.fetch.lock().await;
            return transfer::read(&self.remote, &mut active, position).await;
        }
        if let Some(chunk) = self.cached(position, size) {
            return Ok(chunk);
        }
        let mut active = self.fetch.lock().await;
        if let Some(chunk) = self.cached(position, size) {
            return Ok(chunk);
        }
        let chunk = if active.0.provider() == "youtube" {
            transfer::read(&self.remote, &mut active, position).await?
        } else {
            active.read(position).await?
        };
        chunk.index(position, size).ok_or(INVALID)?;
        self.remember(&chunk);
        Ok(chunk)
    }
}

impl SegmentSource for Buffered {
    fn provider(&self) -> &'static str {
        self.source.0.provider()
    }

    fn url(&self) -> &str {
        self.source.0.url()
    }

    fn size(&self) -> u64 {
        self.source.0.size()
    }

    fn duration_ms(&self) -> Option<u64> {
        self.source.0.duration_ms()
    }

    fn buffered_bytes(&self) -> Option<u64> {
        Some(self.bytes.load(Ordering::Relaxed))
    }

    fn buffered_chunk(&self, position: u64) -> BoxFuture<'_, Option<Chunk>> {
        Box::pin(async move {
            let size = self.size();
            if position >= size || size > MAX_BYTES {
                return None;
            }
            loop {
                let arrived = self.arrived.notified();
                if let Some(chunk) = self.cached(position, size) {
                    return Some(chunk);
                }
                arrived.await;
            }
        })
    }

    fn chunk(&self, position: u64) -> BoxFuture<'_, Result<Chunk, SegmentError>> {
        Box::pin(self.read(position))
    }
}
