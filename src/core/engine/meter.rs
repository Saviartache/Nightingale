use super::equalizer::MAX_CHANNELS;
use std::f32::consts::PI;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

const WINDOWS_PER_SECOND: u32 = 200;
const SUSPENDED: u64 = 1 << 63;
const RESET: u64 = 1 << 62;
const WINDOW: u64 = 1 << 32;
const LISTEN: u64 = 16 * WINDOW;

/// One reader. High word counts down 80 ms of demand, low word holds the
/// four maxima since the previous redraw. Swapping both prevents torn peaks.
#[derive(Clone, Debug, Default)]
pub(crate) struct Levels(Arc<AtomicU64>);

impl Levels {
    pub(crate) fn sample(&self) -> [f32; 4] {
        let frame = self
            .0
            .try_update(Relaxed, Relaxed, |v| {
                (v != SUSPENDED).then_some((v & RESET) | LISTEN)
            })
            .unwrap_or_default();
        (frame as u32).to_ne_bytes().map(|x| f32::from(x) / 255.0)
    }

    pub(super) fn suspend(&self) {
        self.0.store(SUSPENDED, Relaxed);
    }

    pub(super) fn resume(&self) {
        // The entire pause may fit between two audio control checks. Only
        // the callback may re-arm publication after clearing its old window.
        self.0.store(RESET, Relaxed);
    }

    fn demand(&self) -> (bool, bool) {
        let mut word = self.0.load(Relaxed);
        let reset = word & RESET != 0;
        if reset {
            word = self.0.fetch_and(!RESET, Relaxed) & !RESET;
        }
        (!matches!(word, 0 | SUSPENDED), reset)
    }

    fn publish(&self, frame: [f32; 4]) {
        let values = frame.map(|x| (255.0 * x).round() as u8);
        let mut old = self.0.load(Relaxed);
        // A redraw can drain the previous frame concurrently. Never spin in
        // the device callback, even if the UI repeatedly changes playback.
        for _ in 0..2 {
            if old == 0 || old & (SUSPENDED | RESET) != 0 {
                return;
            }
            let previous = (old as u32).to_ne_bytes();
            let peaks = std::array::from_fn(|i| previous[i].max(values[i]));
            let remaining = (old & !(WINDOW - 1)) - WINDOW;
            let next = if remaining == 0 {
                0
            } else {
                remaining | u64::from(u32::from_ne_bytes(peaks))
            };
            match self.0.compare_exchange(old, next, Relaxed, Relaxed) {
                Ok(_) => return,
                Err(current) => old = current,
            }
        }
    }
}

#[derive(Default)]
struct Analysis {
    filters: [[f32; 2]; MAX_CHANNELS],
    channel: usize,
    count: usize,
    power: [f32; 3],
    peak: f32,
    envelope: f32,
}

pub(super) struct Meter {
    levels: Levels,
    active: bool,
    channels: usize,
    window: usize,
    coefficients: [f32; 2],
    analysis: Analysis,
}

impl Meter {
    pub(super) fn new(levels: Levels, rate: u32, channels: usize) -> Self {
        let coefficients = [180.0, 3_000.0].map(|hz| {
            let g = (PI * hz / rate as f32).tan();
            g / (1.0 + g)
        });
        Self {
            levels,
            active: false,
            channels,
            window: (rate / WINDOWS_PER_SECOND) as usize * channels,
            coefficients,
            analysis: Analysis::default(),
        }
    }

    pub(super) fn refresh(&mut self, paused: bool) {
        let (listening, reset) = self.levels.demand();
        let enabled = !paused && listening;
        if self.active && (reset || !enabled) {
            self.analysis = Analysis::default();
        }
        self.active = enabled;
    }

    pub(super) fn finish(&self) {
        self.levels.suspend();
    }

    pub(super) fn underrun(&mut self) {
        if self.active {
            self.emit();
            self.analysis = Analysis::default();
        }
    }

    pub(super) fn push(&mut self, sample: f32) {
        if !self.active {
            return;
        }
        let x = if sample.is_finite() {
            sample.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        let state = &mut self.analysis;
        let [lo, hi] = &mut state.filters[state.channel];
        let bass = low_pass(x, lo, self.coefficients[0]);
        let upper = low_pass(x, hi, self.coefficients[1]);
        let mid = upper - bass;
        let high = x - upper;
        state.power[0] += bass * bass;
        state.power[1] += mid * mid;
        state.power[2] += high * high;
        state.peak = state.peak.max(x.abs());
        state.channel += 1;
        if state.channel == self.channels {
            state.channel = 0;
        }
        state.count += 1;
        if state.count == self.window {
            self.emit();
        }
    }

    fn emit(&mut self) {
        let state = &mut self.analysis;
        let rms = state.power.map(|p| (p / self.window as f32).sqrt());
        let [low, mid, high] = rms;
        let attack = ((state.peak - state.envelope * 1.05) * 2.5).clamp(0.0, 1.0);
        self.levels.publish([
            low / (low + 0.18),
            mid / (mid + 0.12),
            high / (high + 0.09),
            attack,
        ]);
        state.envelope = state.peak.max(state.envelope * 0.94);
        state.power = [0.0; 3];
        state.peak = 0.0;
        state.count = 0;
    }
}

impl Drop for Meter {
    fn drop(&mut self) {
        self.finish();
    }
}

// Bilinear one-pole filter, independent for each channel before summing power.
fn low_pass(input: f32, delay: &mut f32, coefficient: f32) -> f32 {
    let delta = (input - *delay) * coefficient;
    let output = *delay + delta;
    let next = output + delta;
    *delay = if next.abs() < 1e-20 { 0.0 } else { next };
    output
}
