use crate::core::engine::NORMAL_SPEED;
use std::mem;
use tokio::sync::mpsc::{Receiver, Sender, error::TryRecvError};

// Keep decoded blocks intact: the worker counts recycled samples in media time.
pub(super) struct Frames {
    channels: usize,
    input: Receiver<Vec<f32>>,
    recycle: Sender<Vec<f32>>,
    block: Vec<f32>,
    lookahead: Option<Vec<f32>>,
    offset: usize,
    speed: u16,
    fraction: u16,
}

impl Frames {
    pub(super) fn new(
        channels: usize,
        input: Receiver<Vec<f32>>,
        recycle: Sender<Vec<f32>>,
        block: Vec<f32>,
        speed: u16,
    ) -> Self {
        Self {
            channels,
            input,
            recycle,
            block,
            lookahead: None,
            offset: 0,
            speed,
            fraction: 0,
        }
    }

    pub(super) fn set_speed(&mut self, speed: u16) {
        self.speed = speed;
        if speed == NORMAL_SPEED {
            self.fraction = 0;
        }
    }

    pub(super) fn next(&mut self) -> Result<f32, TryRecvError> {
        while self.offset >= self.block.len() {
            if !self.block.is_empty() {
                self.offset -= self.block.len();
                self.recycle
                    .try_send(mem::take(&mut self.block))
                    .map_err(|_| TryRecvError::Disconnected)?;
            }
            self.block = match self.lookahead.take() {
                Some(block) => block,
                None => self.input.try_recv()?,
            };
        }
        let sample = self.block[self.offset];
        self.offset += 1;
        if self.speed == NORMAL_SPEED {
            return Ok(sample);
        }
        Ok(self.resample(sample))
    }

    fn resample(&mut self, mut sample: f32) -> f32 {
        if self.fraction != 0 {
            let next = self.next_frame().unwrap_or(sample);
            sample += (next - sample) * (f32::from(self.fraction) / f32::from(NORMAL_SPEED));
        }
        // Advance only after the last channel. Integer hundredths avoid clock drift.
        if self.offset.is_multiple_of(self.channels) {
            let step = self.fraction + self.speed;
            self.offset -= self.channels;
            self.offset += usize::from(step / NORMAL_SPEED) * self.channels;
            self.fraction = step % NORMAL_SPEED;
        }
        sample
    }

    fn next_frame(&mut self) -> Option<f32> {
        let next = self.offset - 1 + self.channels;
        if next < self.block.len() {
            return Some(self.block[next]);
        }
        // At a block boundary, either interpolate all channels or hold the last frame.
        let channel = next - self.block.len();
        if channel == 0 && self.lookahead.is_none() {
            self.lookahead = self.input.try_recv().ok();
        }
        self.lookahead.as_ref()?.get(channel).copied()
    }
}
