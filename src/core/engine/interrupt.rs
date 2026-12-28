use super::request::Request;
use crate::core::SegmentError;
use std::sync::{Arc, OnceLock};
use tokio::{runtime::Handle, sync::watch};

#[derive(Clone)]
pub(super) struct Interrupt {
    pub(super) runtime: Handle,
    // The decoder may turn a failed Read into EOF. Keep the cause for this revision.
    pub(super) segment_error: Arc<OnceLock<SegmentError>>,
    requests: watch::Receiver<Request>,
    revision: u64,
    cancel: Option<watch::Receiver<()>>,
}

impl Interrupt {
    pub fn new(runtime: Handle, requests: watch::Receiver<Request>, revision: u64) -> Self {
        Self {
            runtime,
            segment_error: Arc::default(),
            requests,
            revision,
            cancel: None,
        }
    }

    pub fn cancel_on_drop(&mut self) -> watch::Sender<()> {
        let (sender, receiver) = watch::channel(());
        self.cancel = Some(receiver);
        sender
    }

    pub fn started_at_zero(&self) -> bool {
        self.requests.borrow().position == 0
    }

    // Called only on the decoder thread. A replacement track, seek or stop
    // cancels pending HTTP and device operations using the caller's runtime.
    pub fn wait<F: Future>(&mut self, work: F) -> Result<F::Output, String> {
        self.runtime.block_on(async {
            tokio::select! {
                biased;
                _ = self.requests.wait_for(|q| q.revision != self.revision) =>
                    Err("Воспроизведение прервано".into()),
                _ = async { self.cancel.as_mut().unwrap().changed().await }, if self.cancel.is_some() =>
                    Err("Предпросмотр отменён".into()),
                value = work => Ok(value),
            }
        })
    }
}
