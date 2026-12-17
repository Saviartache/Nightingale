use crate::core::engine::{NORMAL_SPEED, POSITION_INTERVAL_MS};
use uikit::time::Instant;

// A small margin in media time absorbs irregular delivery of consecutive blocks.
const JITTER_MS: u64 = 32;

#[derive(Default)]
pub(super) struct Clock {
    sample: u64,
    speed: u16,
    anchor: Option<Instant>,
    position: u64,
    continuous: bool,
}

impl Clock {
    pub(super) fn sync(&mut self, sample: u64, speed: u16, now: Instant) {
        if self.sample == sample && self.speed == speed {
            return;
        }
        let estimate = self.at(now);
        let step = sample.saturating_sub(self.sample);
        // A block may round down by 1 ms at some decoder sample rates.
        self.continuous = speed != 0
            && self.speed == speed
            && step.abs_diff(POSITION_INTERVAL_MS) <= 1
            && estimate.abs_diff(sample) <= JITTER_MS;
        self.position = if self.sample == sample || self.continuous {
            estimate
        } else {
            sample
        };
        self.sample = sample;
        self.speed = speed;
        self.anchor = (speed != 0).then_some(now);
    }

    pub(super) fn at(&self, now: Instant) -> u64 {
        let Some(anchor) = self.anchor else {
            return self.position;
        };
        let elapsed = now.saturating_duration_since(anchor).as_millis() as u64;
        let delta = elapsed.saturating_mul(self.speed.into()) / u64::from(NORMAL_SPEED);
        if self.continuous {
            // Start exactly where the last frame left off and converge to the
            // next audio boundary, without carrying the correction forward.
            if delta < POSITION_INTERVAL_MS {
                let next = self.sample.saturating_add(POSITION_INTERVAL_MS);
                return self.position + (next - self.position) * delta / POSITION_INTERVAL_MS;
            }
            return self.sample.saturating_add(delta).min(self.limit());
        }
        self.position.saturating_add(delta).min(self.limit())
    }

    pub(super) fn advancing(&self, position: u64) -> bool {
        self.speed != 0 && position < self.limit()
    }

    fn limit(&self) -> u64 {
        let margin = if self.continuous { JITTER_MS } else { 0 };
        self.sample
            .saturating_add(POSITION_INTERVAL_MS + margin)
            .max(self.position)
    }
}
