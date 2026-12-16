#[cfg(test)]
#[path = "../../../../../tests/app/fullscreen_history.rs"]
mod tests;

use crate::storage::LineEffects;
use iced::time::{Duration, Instant};
use std::collections::VecDeque;

const STEP: Duration = Duration::from_millis(8);
// Keep both interpolation endpoints even when the latest frame is still provisional.
const CAPACITY: usize = *LineEffects::DELAY_MS.end() as usize * 3 / STEP.as_millis() as usize + 2;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Sample {
    pub(super) phases: [f32; 3],
    pub(super) bend: [f32; 3],
    pub(super) audio: [f32; 4],
}

impl Sample {
    fn interpolate(self, other: Self, t: f32) -> Self {
        let mix = |a: f32, b: f32| a + (b - a) * t;
        Self {
            phases: std::array::from_fn(|i| mix(self.phases[i], other.phases[i])),
            bend: std::array::from_fn(|i| mix(self.bend[i], other.bend[i])),
            audio: std::array::from_fn(|i| mix(self.audio[i], other.audio[i])),
        }
    }
}

#[derive(Default)]
pub(super) struct History {
    frames: VecDeque<(Instant, Sample)>,
}

impl History {
    pub(super) fn record(&mut self, now: Instant, sample: Sample) {
        let len = self.frames.len();
        if len > 0 {
            let last = self.frames[len - 1].0;
            if now < last {
                self.clear();
            } else if now == last || len > 1 && last - self.frames[len - 2].0 < STEP {
                // Coalesce extra input redraws without moving the preceding anchor.
                self.frames[len - 1] = (now, sample);
                return;
            }
        }
        if self.frames.is_empty() {
            self.frames.reserve_exact(CAPACITY);
        } else if self.frames.len() == CAPACITY {
            self.frames.pop_front();
        }
        self.frames.push_back((now, sample));
    }

    pub(super) fn clear(&mut self) {
        self.frames.clear();
    }

    pub(super) fn taps(&self, delay_ms: u16) -> [Sample; 4] {
        let Some(&(now, _)) = self.frames.back() else {
            return [Sample::default(); 4];
        };
        let delay = Duration::from_millis(u64::from(delay_ms));
        [delay / 2, delay, delay * 2, delay * 3].map(|age| self.at(now, age))
    }

    fn at(&self, now: Instant, age: Duration) -> Sample {
        let target = now.checked_sub(age).unwrap_or(self.frames[0].0);
        let next = self.frames.partition_point(|(time, _)| *time < target);
        let (end, b) = self.frames[next];
        if next == 0 || target == end {
            return b;
        }
        let (start, a) = self.frames[next - 1];
        a.interpolate(b, (target - start).div_duration_f32(end - start))
    }
}
