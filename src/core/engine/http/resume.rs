use super::{Client, Meta, Response, Slot, response};
use std::time::Duration;

// A new recovery requires substantial progress, even after a short 206.
const PROGRESS: u64 = 256 * 1024;
const DELAY: Duration = Duration::from_millis(150);

pub(super) enum Broken {
    Transport,
    /// The server offers different bytes, so they cannot continue this recording.
    Changed,
}

pub(super) struct Resume {
    after: u64,
}

impl Default for Resume {
    fn default() -> Self {
        Self { after: 1 }
    }
}

impl Resume {
    pub fn allow(&mut self, meta: &Meta, position: u64) -> bool {
        if !meta.resumable() || position < self.after {
            return false;
        }
        self.after = position.saturating_add(PROGRESS);
        true
    }
}

pub(super) async fn pause() {
    tokio::time::sleep(DELAY).await;
}

/// Requests the bytes from `start` to the end of the same representation.
pub(super) async fn tail(
    client: &Client,
    slot: &Slot,
    meta: &Meta,
    start: u64,
    length: u64,
) -> Result<Response, Broken> {
    let response = response::get(client, slot, Some((start, meta)))
        .await
        .map_err(|_| Broken::Transport)?;
    if response.url() != slot.url() || !meta.valid_range(&response, start, length) {
        return Err(Broken::Changed);
    }
    Ok(response)
}
