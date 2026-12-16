use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};

#[cfg(test)]
#[path = "../../../tests/core/engine/waveform.rs"]
mod tests;

pub const BINS: usize = 512;

#[derive(Clone, Copy, Debug, Default)]
struct Bin {
    energy: f64,
    count: u64,
}

impl Bin {
    fn rms(self) -> f32 {
        (self.energy / self.count.max(1) as f64).sqrt() as f32
    }
}

/// Source-time waveform shared by the decoder and UI across seeks.
#[derive(Debug)]
pub struct Signal {
    bins: Mutex<[Bin; BINS]>,
    version: AtomicUsize,
}

impl Default for Signal {
    fn default() -> Self {
        Self {
            bins: Mutex::new([Bin::default(); BINS]),
            version: AtomicUsize::new(0),
        }
    }
}

impl Signal {
    pub fn version(&self) -> usize {
        self.version.load(Ordering::Acquire)
    }

    pub fn peaks(&self) -> [f32; BINS] {
        self.peaks_with_prefix(&[])
    }

    pub(crate) fn peaks_with_prefix(&self, prefix: &[f32]) -> [f32; BINS] {
        let bins = *self.bins.lock().unwrap_or_else(PoisonError::into_inner);
        let mut peaks = bins.map(Bin::rms);
        let count = prefix.len().min(BINS);
        peaks[..count].copy_from_slice(&prefix[..count]);
        normalize(&mut peaks);
        peaks
    }

    pub(super) fn record(
        &self,
        start_ms: u64,
        samples: u64,
        rate: u64,
        duration_ms: u64,
        mut pcm: &[f32],
    ) {
        // Keep sub-millisecond offsets exact. A sample spans 1000 of these units.
        let rate = u128::from(rate);
        let total = u128::from(duration_ms) * rate;
        let mut position = (u128::from(start_ms) * rate).saturating_add(u128::from(samples) * 1000);
        if pcm.is_empty() || position >= total || total > u128::MAX / BINS as u128 {
            return;
        }
        while !pcm.is_empty() && position < total {
            let index = position * BINS as u128 / total;
            let end = ((index + 1) * total).div_ceil(BINS as u128);
            let count = (end - position).div_ceil(1000).min(pcm.len() as u128);
            let (chunk, rest) = pcm.split_at(count as usize);
            self.accumulate(index as usize, chunk);
            position += count * 1000;
            pcm = rest;
        }
        self.version.fetch_add(1, Ordering::Release);
    }

    fn accumulate(&self, index: usize, samples: &[f32]) {
        // Only the two additions share a lock with a UI snapshot.
        let energy = samples.iter().fold(0.0, |sum, &sample| {
            if !sample.is_finite() {
                return sum;
            }
            let sample = f64::from(sample.clamp(-1.0, 1.0));
            sample.mul_add(sample, sum)
        });
        let mut bins = self.bins.lock().unwrap_or_else(PoisonError::into_inner);
        let bin = &mut bins[index];
        bin.energy += energy;
        bin.count = bin.count.saturating_add(samples.len() as u64);
    }
}

pub fn normalize(peaks: &mut [f32]) {
    let max = peaks
        .iter()
        .copied()
        .filter(|value| value.is_finite())
        .fold(0.0, f32::max);
    for peak in peaks {
        *peak = if peak.is_finite() && *peak > 0.0 {
            (*peak / max).sqrt()
        } else {
            0.0
        };
    }
}
