use futures::future::BoxFuture;
use std::{fmt, sync::Arc, time::Duration};

#[derive(Clone, Debug)]
pub enum SegmentError {
    Forbidden(Option<Duration>),
    Interrupted(String),
    Invalid(String),
}

impl From<String> for SegmentError {
    fn from(error: String) -> Self {
        Self::Invalid(error)
    }
}

impl From<&str> for SegmentError {
    fn from(error: &str) -> Self {
        Self::Invalid(error.into())
    }
}

impl From<SegmentError> for String {
    fn from(error: SegmentError) -> Self {
        match error {
            SegmentError::Forbidden(_) => error.to_string(),
            SegmentError::Invalid(message) | SegmentError::Interrupted(message) => message,
        }
    }
}

impl fmt::Display for SegmentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Forbidden(_) => f.write_str("YouTube отклонил запрос аудио · HTTP 403"),
            Self::Invalid(message) | Self::Interrupted(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for SegmentError {}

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

    /// Opaque identifier of a byte-identical rendition across temporary URLs.
    fn version(&self) -> Option<&str> {
        None
    }

    fn refresh(&self) -> Option<BoxFuture<'_, Result<Segments, String>>> {
        None
    }

    /// Distinct bytes retained across reads, if this source supports full buffering.
    fn buffered_bytes(&self) -> Option<u64> {
        None
    }

    /// Wait for a retained range without making a request to the provider.
    fn buffered_chunk(&self, _position: u64) -> BoxFuture<'_, Option<Chunk>> {
        Box::pin(std::future::ready(None))
    }

    /// Return a nonempty chunk containing `position`. Keep the initial chunk
    /// available for reuse after prefetch. Dropping the future cancels the read.
    fn chunk(&self, position: u64) -> BoxFuture<'_, Result<Chunk, SegmentError>>;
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
    pub(crate) fn matches_recording(&self, source: &dyn SegmentSource) -> bool {
        self.0.provider() == source.provider()
            && self
                .0
                .version()
                .is_some_and(|v| !v.is_empty() && Some(v) == source.version())
            && self.0.size() == source.size()
            && self.0.duration_ms() == source.duration_ms()
    }

    pub(crate) async fn read(&self, position: u64) -> Result<Chunk, SegmentError> {
        self.0.chunk(position).await.map_err(|failure| {
            let (SegmentError::Invalid(error) | SegmentError::Interrupted(error)) = &failure else {
                return failure;
            };
            if error.is_empty()
                || error.len() > 512
                || error.contains(['/', '\\', '?', '%', '='])
                || error.chars().any(char::is_control)
            {
                "Не удалось получить фрагмент аудиозаписи".into()
            } else {
                failure
            }
        })
    }
}

impl fmt::Debug for Segments {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Segments").field(&self.0.provider()).finish()
    }
}
