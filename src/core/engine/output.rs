mod frames;

use super::{
    equalizer::{Equalizer, MAX_CHANNELS},
    native::Request,
};
use crate::core::equalizer::Curve;
use frames::Frames;
use rodio::{ChannelCount, DeviceSinkBuilder, MixerDeviceSink, SampleRate, Source};
use std::{mem, time::Duration};
use tokio::sync::{mpsc, watch};

const BLOCKS: usize = 4;

#[cfg(test)]
#[path = "../../../tests/core/engine/pcm.rs"]
mod tests;

pub(super) struct Output {
    pub device: Device,
    audio: mpsc::Sender<Vec<f32>>,
    recycled: mpsc::Receiver<Vec<f32>>,
    pending: usize,
    block_size: usize,
    exhausted: bool,
}

pub(super) struct Device {
    sink: MixerDeviceSink,
    errors: mpsc::Receiver<()>,
}

impl Device {
    fn acquire(previous: Option<Self>) -> Result<Self, String> {
        if let Some(mut device) = previous
            && matches!(
                device.errors.try_recv(),
                Err(mpsc::error::TryRecvError::Empty)
            )
        {
            return Ok(device);
        }
        let (fail, errors) = mpsc::channel(1);
        let mut sink = DeviceSinkBuilder::from_default_device()
            .and_then(|b| {
                b.with_error_callback(move |_| {
                    let _ = fail.try_send(());
                })
                .open_sink_or_fallback()
            })
            .map_err(|_| "Устройство аудиовывода недоступно")?;
        sink.log_on_drop(false);
        Ok(Self { sink, errors })
    }
}

impl Output {
    pub fn open(
        decoder: &mut impl Source,
        requests: watch::Receiver<Request>,
        revision: u64,
        previous: Option<Device>,
        events: frames::Events,
    ) -> Result<Self, String> {
        let channels = decoder.channels();
        let rate = decoder.sample_rate();
        if usize::from(channels.get()) > MAX_CHANNELS || !(8_000..=384_000).contains(&rate.get()) {
            return Err("Неподдерживаемые параметры аудио".into());
        }
        let block_size = (rate.get() / 4) as usize * channels.get() as usize;
        let first = decoder.take(block_size).collect::<Vec<_>>();
        if first.is_empty() {
            return Err("В источнике нет аудиоданных".into());
        }
        let (audio, input) = mpsc::channel(BLOCKS);
        let (recycle, recycled) = mpsc::channel(BLOCKS);
        let mut pcm = Pcm::new(channels, rate, requests, revision, input, recycle, first)?;
        pcm.frames.events = Some((revision, events));
        let device = Device::acquire(previous)?;
        device.sink.mixer().add(pcm);
        Ok(Self {
            device,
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

    pub async fn consumed(&mut self) -> Result<Vec<f32>, String> {
        tokio::select! {
            _ = self.device.errors.recv() => Err("Ошибка устройства аудиовывода".into()),
            block = self.recycled.recv() => {
                self.pending -= 1;
                block.ok_or_else(|| "Аудиовывод остановлен".into())
            }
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

impl Source for Pcm {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> ChannelCount {
        self.channels
    }

    fn sample_rate(&self) -> SampleRate {
        self.rate
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }
}
