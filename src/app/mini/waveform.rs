use super::{Action, Message, Task};
use crate::core::Track;
use crate::core::engine::LocalMedia;
use crate::storage::Storage;
use lofty::{config::ParseOptions, prelude::AudioFile, probe::Probe};
use rodio::{Decoder, Source};
use std::io::{BufReader, Seek};
use std::sync::{Arc, Weak};

const BINS: usize = 512;
// Cap work even for a decoder reporting an incorrect or unbounded duration.
const SAMPLE_LIMIT: usize = 48_000 * 2 * 60 * 20;

#[derive(Clone, Default)]
pub(crate) struct Analysis {
    peaks: Arc<[f32]>,
    bitrate_kbps: Option<u32>,
    sample_rate_hz: Option<u32>,
}

#[derive(Default)]
pub(in crate::app) struct Waveform {
    path: Option<String>,
    ticket: u64,
    pending: Option<Arc<()>>,
    pub(in crate::app) peaks: Arc<[f32]>,
    pub(in crate::app) bitrate_kbps: Option<u32>,
    pub(in crate::app) sample_rate_hz: Option<u32>,
}

impl Waveform {
    pub(super) fn cancel(&mut self) {
        if self.pending.take().is_some() {
            self.path = None;
        }
    }

    pub(super) fn sync(&mut self, storage: &Storage, track: Option<&Track>) -> Task<Message> {
        let path = track.and_then(|t| t.local_path.as_deref());
        if self.path.as_deref() == path {
            return Task::none();
        }
        self.cancel();
        self.peaks = Arc::default();
        self.bitrate_kbps = None;
        self.sample_rate_hz = None;
        self.path = path.map(str::to_owned);
        let Some(path) = self.path.clone() else {
            return Task::none();
        };
        let bitrate = track.and_then(Track::bitrate_kbps);
        let storage = storage.clone();
        self.ticket = self.ticket.wrapping_add(1);
        let ticket = self.ticket;
        let active = Arc::downgrade(self.pending.insert(Arc::new(())));
        Task::perform(
            async move {
                let job = move || analyze(&storage, &path, bitrate, &active);
                match tokio::task::spawn_blocking(job).await {
                    Ok(analysis) => analysis.unwrap_or_default(),
                    Err(_) => {
                        eprintln!(r#"{{"event":"waveform_worker_failed"}}"#);
                        Analysis::default()
                    }
                }
            },
            move |analysis| Message::MiniAction(Action::Peaks(ticket, analysis)),
        )
    }

    pub(super) fn loaded(&mut self, ticket: u64, analysis: Analysis) {
        if ticket == self.ticket && self.pending.take().is_some() {
            self.peaks = analysis.peaks;
            self.bitrate_kbps = analysis.bitrate_kbps;
            self.sample_rate_hz = analysis.sample_rate_hz;
        }
    }
}

fn analyze(
    storage: &Storage,
    path: &str,
    bitrate: Option<u32>,
    active: &Weak<()>,
) -> Option<Analysis> {
    if active.strong_count() == 0 {
        return None;
    }
    let mut file = storage.open_audio(path).ok()?;
    let bitrate_kbps = if bitrate.is_none() {
        let bitrate = probe_bitrate(&mut file);
        file.rewind().ok()?;
        bitrate
    } else {
        bitrate
    };
    let decoder = Decoder::try_from(file).ok()?;
    let hz = decoder.sample_rate().get();
    let rate = f64::from(hz) * f64::from(decoder.channels().get());
    let duration = decoder.total_duration().unwrap_or_default();
    let total = (rate * duration.as_secs_f64()).round() as usize;
    Some(Analysis {
        peaks: envelope(decoder, total, active).unwrap_or_default(),
        bitrate_kbps,
        sample_rate_hz: Some(hz),
    })
}

fn probe_bitrate(file: &mut std::fs::File) -> Option<u32> {
    let options = ParseOptions::new().read_tags(false).read_cover_art(false);
    Probe::new(BufReader::new(file))
        .options(options)
        .guess_file_type()
        .ok()?
        .read()
        .ok()?
        .properties()
        .audio_bitrate()
        .filter(|&value| value != 0)
}

fn envelope(
    mut audio: impl Iterator<Item = f32>,
    total: usize,
    active: &Weak<()>,
) -> Option<Arc<[f32]>> {
    if !(1..=SAMPLE_LIMIT).contains(&total) {
        return None;
    }
    let count = BINS.min(total);
    let mut peaks = Vec::with_capacity(count);
    for bin in 0..count {
        if active.strong_count() == 0 {
            return None;
        }
        let samples = ((bin + 1) as u64 * total as u64 / count as u64)
            - (bin as u64 * total as u64 / count as u64);
        let energy = audio.by_ref().take(samples as usize).fold(0.0, |sum, s| {
            let sample = s.clamp(-1.0, 1.0);
            sample.mul_add(sample, sum)
        });
        peaks.push((energy / samples as f32).sqrt());
    }
    let max = peaks.iter().copied().fold(f32::EPSILON, f32::max);
    for peak in &mut peaks {
        *peak = (*peak / max).sqrt();
    }
    Some(peaks.into())
}

#[cfg(test)]
#[path = "../../../tests/app/waveform.rs"]
mod tests;
