use crate::core::engine::{NORMAL_SPEED, PlaybackEvent};
use std::mem;
use tokio::sync::mpsc::{Receiver, Sender, error::TryRecvError};

#[cfg(test)]
#[path = "../../../../tests/core/engine/frames.rs"]
mod tests;

pub(super) type Events = futures::channel::mpsc::Sender<(u64, PlaybackEvent)>;

// Each empty read inserts 5 ms of silence. Ignore short scheduling gaps.
const THRESHOLD: u8 = 20;

// Keep decoded blocks intact: the worker counts recycled samples in media time.
pub(super) struct Frames {
    pub(super) events: Option<(u64, Events)>,
    gaps: u8,
    reported_buffering: bool,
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
            events: None,
            gaps: 0,
            reported_buffering: false,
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

    pub(super) fn reattached(&mut self) {
        self.reported_buffering = true;
        self.gaps = THRESHOLD;
    }

    pub(super) fn resume_if_ready(&mut self) {
        if self.reported_buffering && self.offset < self.block.len() {
            self.gaps = 0;
            self.report(false);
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
            self.block = self.receive()?;
        }
        let sample = self.block[self.offset];
        self.offset += 1;
        if self.speed == NORMAL_SPEED {
            return Ok(sample);
        }
        Ok(self.resample(sample))
    }

    fn receive(&mut self) -> Result<Vec<f32>, TryRecvError> {
        let next = match self.lookahead.take() {
            Some(block) => Ok(block),
            None => self.input.try_recv(),
        };
        match next {
            Ok(_) => self.gaps = 0,
            Err(TryRecvError::Empty) => self.gaps = self.gaps.saturating_add(1),
            Err(TryRecvError::Disconnected) => return next,
        }
        self.report(self.gaps >= THRESHOLD);
        next
    }

    fn report(&mut self, buffering: bool) {
        // A full UI queue defers only the latest state until the next block or gap.
        if self.reported_buffering != buffering
            && let Some((revision, events)) = &mut self.events
            && events
                .try_send((*revision, PlaybackEvent::Buffering(buffering)))
                .is_ok()
        {
            self.reported_buffering = buffering;
        }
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
