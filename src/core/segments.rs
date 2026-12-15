use futures::future::BoxFuture;
use std::{fmt, sync::Arc};

/// A contiguous region of a single encoded audio file, addressed in bytes.
#[derive(Clone)]
pub struct Chunk {
    pub offset: u64,
    pub data: Arc<[u8]>,
}

impl Chunk {
    /// Validate the complete chunk before exposing any of its bytes.
    pub(crate) fn index(&self, position: u64, length: u64) -> Option<usize> {
        let end = self.offset.checked_add(self.data.len() as u64)?;
        if end > length || position >= end {
            return None;
        }
        usize::try_from(position.checked_sub(self.offset)?).ok()
    }
}

/// A seekable recording. The URL, size and byte contents must remain stable.
pub trait SegmentSource: Send + Sync {
    fn provider(&self) -> &'static str;
    fn url(&self) -> &str;
    fn size(&self) -> u64;

    /// Duration advertised by the provider for streams without a container duration.
    fn duration_ms(&self) -> Option<u64> {
        None
    }

    /// Distinct bytes retained across reads, if this source supports full buffering.
    fn buffered_bytes(&self) -> Option<u64> {
        None
    }

    /// Return a nonempty chunk containing `position`. Keep the initial chunk
    /// available for reuse after prefetch. Dropping the future cancels the read.
    fn chunk(&self, position: u64) -> BoxFuture<'_, Result<Chunk, String>>;
}

#[derive(Clone)]
pub struct Segments(pub Arc<dyn SegmentSource>);

impl PartialEq for Segments {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for Segments {}

impl Segments {
    pub(crate) async fn read(&self, position: u64) -> Result<Chunk, String> {
        self.0.chunk(position).await.map_err(|error| {
            if error.is_empty()
                || error.len() > 512
                || error.contains(['/', '\\', '?', '%', '='])
                || error.chars().any(char::is_control)
            {
                "Не удалось получить фрагмент аудиозаписи".to_string()
            } else {
                error
            }
        })
    }
}

impl fmt::Debug for Segments {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Segments").field(&self.0.provider()).finish()
    }
}
