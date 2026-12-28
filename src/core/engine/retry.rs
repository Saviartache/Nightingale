use reqwest::{Response, header};
use std::time::Duration;

#[cfg(test)]
#[path = "../../../tests/core/engine/recovery.rs"]
mod tests;

const PLAYBACK_DELAYS: [Duration; 5] = [
    Duration::from_secs(1),
    Duration::from_secs(1),
    Duration::from_secs(5),
    Duration::from_secs(5),
    Duration::from_secs(10),
];
// Audio played past a failure before the next one gets the full set of attempts.
const RECOVERED_MS: u64 = 10_000;
const MAX_REFUSALS: u32 = 5;
const MAX_RETRY_AFTER: Duration = Duration::from_secs(60);

/// Schedule of automatic playback attempts after an error.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Recovery {
    attempt: usize,
    failed_at: u64,
}

impl Recovery {
    pub const ATTEMPTS: usize = PLAYBACK_DELAYS.len();

    /// The pause before the next attempt, or None once all of them have failed.
    pub fn retry(&mut self, position_ms: u64) -> Option<Duration> {
        let delay = *PLAYBACK_DELAYS.get(self.attempt)?;
        self.attempt += 1;
        self.failed_at = position_ms;
        Some(delay)
    }

    /// A source that starts and fails at the same place must not be reopened forever.
    pub fn progress(&mut self, position_ms: u64) {
        if self.attempt != 0 && position_ms >= self.failed_at.saturating_add(RECOVERED_MS) {
            *self = Self::default();
        }
    }

    pub fn attempt(&self) -> usize {
        self.attempt
    }
}

pub(crate) fn retry_after(response: &Response) -> Option<Duration> {
    let value = response.headers().get(header::RETRY_AFTER)?.to_str().ok()?;
    let delay = value.trim().parse().ok().map(Duration::from_secs)?;
    Some(delay.min(MAX_RETRY_AFTER))
}

/// Quick HTTP 403 retries while the decoder still has buffered audio.
#[derive(Default)]
pub(super) struct Forbidden(u32);

impl Forbidden {
    /// Returns None when the refusal is persistent and must reach the player.
    pub(super) fn delay(&mut self, retry_after: Option<Duration>) -> Option<Duration> {
        if self.0 == MAX_REFUSALS {
            return None;
        }
        let delay = Duration::from_millis(200 << self.0);
        self.0 += 1;
        Some(delay.max(retry_after.unwrap_or_default()))
    }
}
