use futures::future::BoxFuture;
use std::{fmt, sync::Arc};

/// Time-indexed fMP4. Index zero is the initialization segment, followed by
/// media fragments whose individual byte lengths need not be known up front.
pub trait FragmentSource: Send + Sync {
    fn provider(&self) -> &'static str;
    fn url(&self) -> &str;
    fn duration_ms(&self) -> u64;
    fn fragment_count(&self) -> usize;
    /// Return the media index and the start time of its first audio frame.
    fn fragment_at(&self, ms: u64) -> (usize, u64);
    fn fragment(&self, index: usize) -> BoxFuture<'_, Result<Arc<[u8]>, String>>;

    /// Observe playback's existing downloads. A missing fragment must not start a request.
    fn buffered_fragment(&self, _index: usize) -> BoxFuture<'_, Option<Arc<[u8]>>> {
        Box::pin(std::future::ready(None))
    }
}

#[derive(Clone)]
pub struct Fragments(pub Arc<dyn FragmentSource>);

impl PartialEq for Fragments {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for Fragments {}

impl fmt::Debug for Fragments {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Fragments")
            .field(&self.0.provider())
            .finish()
    }
}
