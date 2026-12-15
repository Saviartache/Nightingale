use super::{Action, Arc, Message, Task};
use crate::core::engine::LocalMedia;
use crate::storage::Storage;
use rodio::{Decoder, Source};
use std::sync::Weak;

const BINS: usize = 512;
// Cap work even for a decoder reporting an incorrect or unbounded duration.
const SAMPLE_LIMIT: usize = 48_000 * 2 * 60 * 20;

#[derive(Default)]
pub(in crate::app) struct Waveform {
    path: Option<String>,
    ticket: u64,
    pending: Option<Arc<()>>,
    pub(in crate::app) peaks: Arc<[f32]>,
}

impl Waveform {
    pub(super) fn cancel(&mut self) {
        if self.pending.take().is_some() {
            self.path = None;
        }
    }

    pub(super) fn sync(&mut self, storage: &Storage, path: Option<&str>) -> Task<Message> {
        if self.path.as_deref() == path {
            return Task::none();
        }
        self.cancel();
        self.peaks = Arc::default();
        self.path = path.map(str::to_owned);
        let Some(path) = self.path.clone() else {
            return Task::none();
        };
        let storage = storage.clone();
        self.ticket = self.ticket.wrapping_add(1);
        let ticket = self.ticket;
        let active = Arc::downgrade(self.pending.insert(Arc::new(())));
        Task::perform(
            async move {
                let job = move || analyze(&storage, &path, &active);
                match tokio::task::spawn_blocking(job).await {
                    Ok(peaks) => peaks.unwrap_or_default(),
                    Err(_) => {
                        eprintln!(r#"{{"event":"waveform_worker_failed"}}"#);
                        Arc::default()
                    }
                }
            },
            move |peaks| Message::MiniAction(Action::Peaks(ticket, peaks)),
        )
    }

    pub(super) fn loaded(&mut self, ticket: u64, peaks: Arc<[f32]>) {
        if ticket == self.ticket && self.pending.take().is_some() {
            self.peaks = peaks;
        }
    }
}

fn analyze(storage: &Storage, path: &str, active: &Weak<()>) -> Option<Arc<[f32]>> {
    if active.strong_count() == 0 {
        return None;
    }
    let file = storage.open_audio(path).ok()?;
    let decoder = Decoder::try_from(file).ok()?;
    let rate = f64::from(decoder.sample_rate().get()) * f64::from(decoder.channels().get());
    let total = (rate * decoder.total_duration()?.as_secs_f64()).round() as usize;
    envelope(decoder, total, active)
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
