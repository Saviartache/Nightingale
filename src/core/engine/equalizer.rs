use crate::core::equalizer::{Curve, FREQUENCIES};
use std::f64::consts::{SQRT_2, TAU};

#[cfg(test)]
#[path = "../../../tests/core/engine/equalizer.rs"]
mod tests;

const BANDS: usize = FREQUENCIES.len();
pub(super) const MAX_CHANNELS: usize = 8;

// Octave peaking biquad, factored into the dry signal and a band-pass
// contribution. Fading the latter to zero also fades its stored energy.
#[derive(Clone, Copy, Default)]
struct Band {
    feedback: [f64; 2],
    mix: f64,
}

impl Band {
    fn new(rate: u32, hz: u32, db: i8) -> Self {
        if hz * 2 >= rate {
            return Self::default();
        }
        let (sin, cos) = (TAU * f64::from(hz) / f64::from(rate)).sin_cos();
        let alpha = sin / (2.0 * SQRT_2);
        let gain = 10_f64.powf(f64::from(db) / 40.0);
        let damping = alpha / gain;
        let norm = (1.0 + damping).recip();
        Self {
            feedback: [2.0 * cos * norm, (damping - 1.0) * norm],
            mix: (alpha * gain - damping) * norm,
        }
    }

    fn process(&self, sample: f64, delay: &mut [f64; 2]) -> f64 {
        let pass = sample + delay[0];
        // Avoid subnormal feedback during prolonged digital silence.
        let pass = if pass.abs() < 1e-24 { 0.0 } else { pass };
        delay[0] = self.feedback[0] * pass + delay[1];
        delay[1] = self.feedback[1] * pass - sample;
        sample + self.mix * pass
    }
}

#[derive(Clone, Copy)]
struct Response {
    bands: [Band; BANDS],
    preamp: f64,
}

impl Response {
    fn new(rate: u32, curve: Curve) -> Self {
        Self {
            bands: std::array::from_fn(|i| Band::new(rate, FREQUENCIES[i], curve.gains[i])),
            preamp: 10_f64.powf(f64::from(curve.level(Some(rate))) / 20.0),
        }
    }

    fn flat(&self) -> bool {
        self.preamp == 1.0 && self.bands.iter().all(|band| band.mix == 0.0)
    }

    fn approach(&mut self, target: &Self, fraction: f64) {
        self.preamp += (target.preamp - self.preamp) * fraction;
        for (band, next) in self.bands.iter_mut().zip(&target.bands) {
            band.mix += (next.mix - band.mix) * fraction;
            for (value, goal) in band.feedback.iter_mut().zip(&next.feedback) {
                *value += (goal - *value) * fraction;
            }
        }
    }
}

pub(super) struct Equalizer {
    rate: u32,
    channels: usize,
    channel: usize,
    delays: [[[f64; 2]; BANDS]; MAX_CHANNELS],
    curve: Curve,
    current: Response,
    target: Response,
    frames_left: u32,
    bypass: bool,
}

impl Equalizer {
    pub(super) fn new(rate: u32, channels: usize, curve: Curve) -> Self {
        let current = Response::new(rate, curve);
        Self {
            rate,
            channels,
            channel: 0,
            delays: [[[0.0; 2]; BANDS]; MAX_CHANNELS],
            curve,
            current,
            target: current,
            frames_left: 0,
            bypass: current.flat(),
        }
    }

    pub(super) fn update(&mut self, curve: Curve) {
        if self.curve == curve {
            return;
        }
        self.curve = curve;
        self.target = Response::new(self.rate, curve);
        if self.bypass && self.target.flat() {
            return;
        }
        for (index, band) in self.current.bands.iter().enumerate() {
            if band.mix == 0.0 && self.target.bands[index].mix != 0.0 {
                for delays in &mut self.delays[..self.channels] {
                    delays[index] = [0.0; 2];
                }
            }
        }
        self.bypass = false;
        self.frames_left = self.rate / 100;
    }

    pub(super) fn process(&mut self, sample: f32, volume: f32) -> f32 {
        if self.bypass {
            return sample * volume;
        }
        let mut audio = if sample.is_finite() {
            f64::from(sample)
        } else {
            0.0
        };
        let delays = &mut self.delays[self.channel];
        for (band, delay) in self.current.bands.iter().zip(delays) {
            if band.mix != 0.0 {
                audio = band.process(audio, delay);
            }
        }
        let output = audio * self.current.preamp * f64::from(volume);
        self.channel += 1;
        if self.channel == self.channels {
            self.channel = 0;
            if self.frames_left > 0 {
                self.advance();
            }
        }
        output.clamp(-1.0, 1.0) as f32
    }

    fn advance(&mut self) {
        if self.frames_left == 1 {
            self.current = self.target;
            self.bypass = self.target.flat();
        } else {
            self.current
                .approach(&self.target, 1.0 / f64::from(self.frames_left));
        }
        self.frames_left -= 1;
    }
}
