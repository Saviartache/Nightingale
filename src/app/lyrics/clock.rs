use crate::core::engine::{NORMAL_SPEED, POSITION_INTERVAL_MS};
use uikit::time::Instant;

#[derive(Default)]
pub(super) struct Clock {
    sample: u64,
    speed: u16,
    anchor: Option<Instant>,
    position: u64,
}

impl Clock {
    pub(super) fn sync(&mut self, sample: u64, speed: u16, now: Instant) {
        if self.sample == sample && self.speed == speed {
            return;
        }
        self.position = if self.sample == sample {
            self.at(now)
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
        // Never run past the next audio block when the device or stream stalls.
        self.position
            .saturating_add(delta)
            .min(self.sample.saturating_add(POSITION_INTERVAL_MS))
    }

    pub(super) fn advancing(&self, position: u64) -> bool {
        self.speed != 0 && position < self.sample.saturating_add(POSITION_INTERVAL_MS)
    }
}
