use crate::core::{Chunk, SegmentSource, Segments};
use futures::future::BoxFuture;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};
use tokio::sync::Mutex as AsyncMutex;

#[cfg(test)]
#[path = "../../../../tests/core/engine/segments/buffer.rs"]
mod tests;

const MAX_BYTES: u64 = 8 * 1024 * 1024;
const MAX_CHUNKS: usize = 4096;
const INVALID: &str = "Неверные границы фрагмента аудиозаписи";

pub(in crate::core::engine) fn eligible(source: &Segments) -> bool {
    (1..=MAX_BYTES).contains(&source.0.size())
}

pub(in crate::core::engine) fn buffered(source: Segments) -> Segments {
    if !eligible(&source) {
        return source;
    }
    Segments(Arc::new(Buffered {
        source,
        chunks: Mutex::default(),
        fetch: AsyncMutex::default(),
    }))
}

struct Buffered {
    source: Segments,
    chunks: Mutex<BTreeMap<u64, Chunk>>,
    fetch: AsyncMutex<()>,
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
    }

    async fn read(&self, position: u64) -> Result<Chunk, String> {
        let size = self.size();
        if position >= size || size > MAX_BYTES {
            return Err(INVALID.into());
        }
        if let Some(chunk) = self.cached(position, size) {
            return Ok(chunk);
        }
        let _fetch = self.fetch.lock().await;
        if let Some(chunk) = self.cached(position, size) {
            return Ok(chunk);
        }
        let chunk = self.source.read(position).await?;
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

    fn chunk(&self, position: u64) -> BoxFuture<'_, Result<Chunk, String>> {
        Box::pin(self.read(position))
    }
}
