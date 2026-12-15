use std::{fmt, sync::Arc};
use tokio::sync::mpsc;

/// Interleaved stereo f32 at 44.1 kHz. Dropping the receiver cancels decoding.
pub type Packets = mpsc::Receiver<Result<Vec<f32>, String>>;

pub trait PcmSource: Send + Sync {
    fn provider(&self) -> &'static str;
    fn duration_ms(&self) -> u64;
    fn start(&self, position_ms: u64) -> Result<Packets, String>;
}

#[derive(Clone)]
pub struct PcmStream(pub Arc<dyn PcmSource>);

impl PartialEq for PcmStream {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for PcmStream {}

impl fmt::Debug for PcmStream {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("PcmStream")
            .field(&self.0.provider())
            .finish()
    }
}
