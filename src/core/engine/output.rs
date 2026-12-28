mod device;
mod frames;

use super::{
    equalizer::{Equalizer, MAX_CHANNELS},
    interrupt::Interrupt,
    request::Request,
    worker::Failure,
};
use crate::core::equalizer::Curve;
pub(super) use device::Device;
use device::Retries;
use frames::Frames;
use rodio::{ChannelCount, SampleRate, Source};
use std::{mem, time::Duration};
use tokio::sync::{mpsc, oneshot, watch};

const BLOCKS: usize = 4;

#[cfg(test)]
#[path = "../../../tests/core/engine/pcm.rs"]
mod tests;

pub(super) struct Output {
    pub device: Option<Device>,
    released: oneshot::Receiver<Box<Pcm>>,
    retries: Retries,
    audio: mpsc::Sender<Vec<f32>>,
    recycled: mpsc::Receiver<Vec<f32>>,
    pending: usize,
    block_size: usize,
    exhausted: bool,
}

enum Feedback {
    Played(Vec<f32>),
    Detached(Box<Pcm>),
}

impl Output {
    pub fn open(
        decoder: &mut impl Source,
        requests: watch::Receiver<Request>,
        revision: u64,
        previous: Option<Device>,
        events: &mut frames::Events,
        interrupt: &mut Interrupt,
    ) -> Result<Self, Failure> {
        let channels = decoder.channels();
        let rate = decoder.sample_rate();
        if usize::from(channels.get()) > MAX_CHANNELS || !(8_000..=384_000).contains(&rate.get()) {
            return Err("Неподдерживаемые параметры аудио".into());
        }
        let block_size = (rate.get() / super::BLOCKS_PER_SECOND) as usize * channels.get() as usize;
        let first = decoder.take(block_size).collect::<Vec<_>>();
        if first.is_empty() {
            return Err("В источнике нет аудиоданных".into());
        }
        let (audio, input) = mpsc::channel(BLOCKS);
        let (recycle, recycled) = mpsc::channel(BLOCKS);
        let mut pcm = Pcm::new(channels, rate, requests, revision, input, recycle, first)?;
        pcm.frames.events = Some((revision, events.clone()));
        let mut retries = Retries::default();
        let device = match Device::acquire(previous) {
            Some(device) => device,
            None => {
                interrupt.wait(retries.reopen(events, revision, || Device::acquire(None)))??
            }
        };
        let released = device.attach(Box::new(pcm));
        Ok(Self {
            device: Some(device),
            released,
            retries,
            audio,
            recycled,
            pending: 1,
            block_size,
            exhausted: false,
        })
    }

    pub fn fill(&mut self, decoder: &mut impl Source, mut block: Vec<f32>) -> Result<bool, String> {
        while self.pending < BLOCKS && !self.exhausted {
            block.clear();
            block.extend(decoder.by_ref().take(self.block_size));
            self.exhausted = block.len() < self.block_size;
            if !block.is_empty() {
                self.audio
                    .try_send(mem::take(&mut block))
                    .map_err(|_| "Аудиовывод прерван")?;
                self.pending += 1;
            }
        }
        Ok(self.pending != 0)
    }

    async fn feedback(&mut self) -> Result<Feedback, Failure> {
        let device = self.device.as_mut().ok_or(Failure::OutputUnavailable)?;
        let released = tokio::select! {
            _ = device.errors.recv() => None,
            pcm = &mut self.released => Some(pcm),
            block = self.recycled.recv() => {
                return block.map(Feedback::Played).ok_or(Failure::OutputUnavailable);
            }
        };
        drop(self.device.take());
        let pcm = match released {
            Some(pcm) => pcm,
            None => tokio::time::timeout(Duration::from_secs(2), &mut self.released)
                .await
                .map_err(|_| Failure::OutputUnavailable)?,
        };
        pcm.map(Feedback::Detached)
            .map_err(|_| Failure::OutputUnavailable)
    }

    pub fn consumed(
        &mut self,
        interrupt: &mut Interrupt,
        events: &mut frames::Events,
        revision: u64,
    ) -> Result<Vec<f32>, Failure> {
        loop {
            let mut pcm = match interrupt.wait(self.feedback())?? {
                Feedback::Played(block) => {
                    self.pending -= 1;
                    return Ok(block);
                }
                Feedback::Detached(pcm) => pcm,
            };
            let device = interrupt.wait(
                self.retries
                    .reopen(events, revision, || Device::acquire(None)),
            )??;
            pcm.reattached();
            self.released = device.attach(pcm);
            self.device = Some(device);
        }
    }
}

// Only decoded buffers cross into the device callback. Underruns insert
// complete silent frames so a late network read never swaps channels.
struct Pcm {
    channels: ChannelCount,
    rate: SampleRate,
    equalizer: Equalizer,
    #[cfg(feature = "desktop")]
    meter: super::meter::Meter,
    requests: watch::Receiver<Request>,
    revision: u64,
    volume: f32,
    paused: bool,
    frames: Frames,
    silence: usize,
    until_update: usize,
}

impl Pcm {
    fn new(
        channels: ChannelCount,
        rate: SampleRate,
        mut requests: watch::Receiver<Request>,
        revision: u64,
        input: mpsc::Receiver<Vec<f32>>,
        recycle: mpsc::Sender<Vec<f32>>,
        block: Vec<f32>,
    ) -> Result<Self, String> {
        #[cfg(feature = "desktop")]
        let levels = requests.borrow().levels.clone();
        let (volume, paused, curve, speed) =
            Self::controls(&mut requests, revision).ok_or("Смена источника")?;
        Ok(Self {
            channels,
            rate,
            equalizer: Equalizer::new(rate.get(), channels.get().into(), curve),
            #[cfg(feature = "desktop")]
            meter: super::meter::Meter::new(levels, rate.get(), channels.get().into()),
            requests,
            revision,
            volume,
            paused,
            frames: Frames::new(channels.get().into(), input, recycle, block, speed),
            silence: 0,
            until_update: 0,
        })
    }

    fn reattached(&mut self) {
        self.frames.reattached();
        self.until_update = 0;
    }

    fn controls(
        requests: &mut watch::Receiver<Request>,
        revision: u64,
    ) -> Option<(f32, bool, Curve, u16)> {
        let state = requests.borrow_and_update();
        (state.revision == revision).then_some((
            state.volume,
            state.paused,
            state.equalizer,
            state.speed,
        ))
    }
}

impl Iterator for Pcm {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.until_update == 0 {
            if self.requests.has_changed().ok()? {
                let (volume, paused, curve, speed) =
                    Self::controls(&mut self.requests, self.revision)?;
                self.volume = volume;
                self.paused = paused;
                self.frames.set_speed(speed);
                self.equalizer.update(curve);
            }
            #[cfg(feature = "desktop")]
            self.meter.refresh(self.paused);
            if !self.paused {
                self.frames.resume_if_ready();
            }
            self.until_update = (self.rate.get() / 100) as usize * self.channels.get() as usize;
        }
        self.until_update -= 1;
        if self.paused {
            return Some(0.0);
        }
        if self.silence != 0 {
            self.silence -= 1;
            return Some(0.0);
        }
        match self.frames.next() {
            Ok(sample) => {
                #[cfg(feature = "desktop")]
                self.meter.push(sample);
                Some(self.equalizer.process(sample, self.volume))
            }
            Err(mpsc::error::TryRecvError::Disconnected) => {
                #[cfg(feature = "desktop")]
                self.meter.finish();
                None
            }
            Err(mpsc::error::TryRecvError::Empty) => {
                #[cfg(feature = "desktop")]
                self.meter.underrun();
                self.silence = (self.rate.get() / 200) as usize * self.channels.get() as usize - 1;
                Some(0.0)
            }
        }
    }
}
