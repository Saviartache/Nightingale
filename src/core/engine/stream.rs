use super::interrupt::Interrupt;
use crate::core::{Packets, PcmStream};
use rodio::{ChannelCount, SampleRate, Source};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;
use tokio::sync::mpsc;

#[cfg(test)]
#[path = "../../../tests/core/engine/stream.rs"]
mod tests;

pub(super) struct Audio {
    data: Packets,
    samples: std::vec::IntoIter<f32>,
    interrupt: Interrupt,
    failed: Arc<AtomicBool>,
    duration: Option<Duration>,
    finished: bool,
}

impl Audio {
    pub fn open(
        stream: &PcmStream,
        position: u64,
        mut interrupt: Interrupt,
        failed: Arc<AtomicBool>,
    ) -> Result<Self, String> {
        let ms = stream.0.duration_ms();
        let start = if ms > 0 && position >= ms {
            0
        } else {
            position
        };
        let mut data = {
            let _context = interrupt.runtime.enter();
            stream.0.start(start)?
        };
        let first = next_packet(&mut data, &mut interrupt)?.ok_or("Нет аудиоданных")?;
        Ok(Self {
            data,
            samples: first.into_iter(),
            interrupt,
            failed,
            duration: (ms > 0).then(|| Duration::from_millis(ms)),
            finished: false,
        })
    }
}

fn next_packet(data: &mut Packets, interrupt: &mut Interrupt) -> Result<Option<Vec<f32>>, String> {
    let packet = match data.try_recv() {
        Ok(result) => Some(result),
        Err(mpsc::error::TryRecvError::Disconnected) => None,
        Err(mpsc::error::TryRecvError::Empty) => interrupt
            .wait(async { tokio::time::timeout(Duration::from_secs(30), data.recv()).await })?
            .map_err(|_| "Истекло время ожидания аудио")?,
    };
    let Some(samples) = packet.transpose()? else {
        return Ok(None);
    };
    if !(2..=16_384).contains(&samples.len())
        || !samples.len().is_multiple_of(2)
        || samples.iter().any(|s| !s.is_finite())
    {
        return Err("Некорректный блок аудио".into());
    }
    Ok(Some(samples))
}

impl Iterator for Audio {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if let Some(sample) = self.samples.next() {
            return Some(sample);
        }
        if self.finished {
            return None;
        }
        match next_packet(&mut self.data, &mut self.interrupt) {
            Ok(Some(samples)) => {
                self.samples = samples.into_iter();
                return self.samples.next();
            }
            Err(_) => self.failed.store(true, Ordering::Relaxed),
            Ok(None) => {}
        }
        self.finished = true;
        None
    }
}

impl Source for Audio {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> ChannelCount {
        ChannelCount::new(2).unwrap()
    }

    fn sample_rate(&self) -> SampleRate {
        SampleRate::new(44_100).unwrap()
    }

    fn total_duration(&self) -> Option<Duration> {
        self.duration
    }
}
