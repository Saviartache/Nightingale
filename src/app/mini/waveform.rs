use super::{Action, Message, Task};
use crate::app::Playback;
use crate::core::engine::{BINS, LocalMedia, NativePlaybackEngine, Preview, Signal, normalize};
use crate::storage::Storage;
use lofty::{config::ParseOptions, prelude::AudioFile, probe::Probe};
use rodio::{Decoder, Source};
use std::io::{BufReader, Seek};
use std::sync::{Arc, Weak};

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
    track: Option<String>,
    path: Option<String>,
    ticket: u64,
    pending: Option<Arc<()>>,
    preview_revision: Option<u64>,
    signal: Option<Arc<Signal>>,
    version: usize,
    complete: bool,
    pub(in crate::app) peaks: Arc<[f32]>,
    pub(in crate::app) bitrate_kbps: Option<u32>,
    pub(in crate::app) sample_rate_hz: Option<u32>,
}

impl Waveform {
    pub(super) fn cancel(&mut self) {
        if self.pending.is_some() {
            self.reset();
        }
    }

    pub(super) fn sync(
        &mut self,
        storage: &Storage,
        player: &Playback,
        native: &NativePlaybackEngine,
    ) -> Task<Message> {
        let Some(track) = player.queue.current() else {
            if self.track.is_some() {
                self.reset();
            }
            return Task::none();
        };
        let path = track.local_path.as_deref().filter(|_| !player.streaming);
        if self.track.as_deref() != Some(&track.id) || self.path.as_deref() != path {
            self.reset();
            self.track = Some(track.id.clone());
            if let Some(path) = path {
                self.path = Some(path.to_owned());
                let path = path.to_owned();
                let bitrate = track.bitrate_kbps();
                let storage = storage.clone();
                return self.start(move |active| analyze(&storage, &path, bitrate, &active));
            }
        }
        if self.complete || !player.active {
            return Task::none();
        }
        self.refresh(native.signal());
        let revision = native.revision();
        if !player.streaming
            || self.preview_revision == Some(revision)
            || native.sample_rate().is_none()
        {
            return Task::none();
        }
        self.preview_revision = Some(revision);
        let Some(preview) = native.preview() else {
            return Task::none();
        };
        let duration = player.duration;
        self.start(move |active| analyze_stream(preview, duration, &active))
    }

    fn reset(&mut self) {
        *self = Self {
            ticket: self.ticket,
            ..Self::default()
        };
    }

    fn refresh(&mut self, signal: Arc<Signal>) {
        if self
            .signal
            .as_ref()
            .is_none_or(|s| !Arc::ptr_eq(s, &signal))
        {
            self.version = 0;
            self.signal = Some(signal.clone());
        }
        let version = signal.version();
        if self.version != version {
            self.version = version;
            let peaks = signal.peaks();
            if self.peaks.len() == BINS {
                Arc::make_mut(&mut self.peaks).copy_from_slice(&peaks);
            } else {
                self.peaks = Arc::from(peaks);
            }
        }
    }

    fn start(
        &mut self,
        job: impl FnOnce(Weak<()>) -> Option<Analysis> + Send + 'static,
    ) -> Task<Message> {
        self.ticket = self.ticket.wrapping_add(1);
        let ticket = self.ticket;
        let active = Arc::downgrade(self.pending.insert(Arc::new(())));
        Task::perform(
            async move {
                match tokio::task::spawn_blocking(move || job(active)).await {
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
            if !analysis.peaks.is_empty() {
                self.complete = true;
                self.peaks = analysis.peaks;
                self.signal = None;
            }
            self.bitrate_kbps = analysis.bitrate_kbps;
            self.sample_rate_hz = analysis.sample_rate_hz;
        }
    }
}

fn analyze_stream(preview: Preview, duration: u64, active: &Weak<()>) -> Option<Analysis> {
    if active.strong_count() == 0 {
        return None;
    }
    let decoder = preview.decode()?;
    let analysis = decode(decoder, duration, None, active);
    (!preview.failed()).then_some(analysis)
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
    Some(decode(decoder, 0, bitrate_kbps, active))
}

fn decode(
    decoder: impl Source,
    duration_ms: u64,
    bitrate_kbps: Option<u32>,
    active: &Weak<()>,
) -> Analysis {
    let hz = decoder.sample_rate().get();
    let rate = f64::from(hz) * f64::from(decoder.channels().get());
    let duration = decoder
        .total_duration()
        .filter(|value| !value.is_zero())
        .unwrap_or_else(|| std::time::Duration::from_millis(duration_ms));
    let total = (rate * duration.as_secs_f64()).round() as usize;
    Analysis {
        peaks: envelope(decoder, total, active).unwrap_or_default(),
        bitrate_kbps,
        sample_rate_hz: Some(hz),
    }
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
    normalize(&mut peaks);
    Some(peaks.into())
}

#[cfg(test)]
#[path = "../../../tests/app/waveform.rs"]
mod tests;
