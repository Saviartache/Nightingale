use super::{Pcm, frames::Events};
use crate::core::engine::{PlaybackEvent, worker::Failure};
use futures::SinkExt;
use rodio::{ChannelCount, DeviceSinkBuilder, MixerDeviceSink, SampleRate, Source};
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};

#[cfg(test)]
#[path = "../../../../tests/core/engine/output.rs"]
mod tests;

pub(in crate::core::engine) struct Device {
    sink: MixerDeviceSink,
    pub(super) errors: mpsc::Receiver<()>,
}

impl Device {
    pub(super) fn acquire(previous: Option<Self>) -> Option<Self> {
        if let Some(mut device) = previous
            && matches!(
                device.errors.try_recv(),
                Err(mpsc::error::TryRecvError::Empty)
            )
        {
            return Some(device);
        }
        let (fail, errors) = mpsc::channel(1);
        let mut sink = DeviceSinkBuilder::from_default_device()
            .and_then(|b| {
                b.with_error_callback(move |_| {
                    let _ = fail.try_send(());
                })
                .open_sink_or_fallback()
            })
            .ok()?;
        sink.log_on_drop(false);
        Some(Self { sink, errors })
    }

    pub(super) fn attach(&self, pcm: Box<Pcm>) -> oneshot::Receiver<Box<Pcm>> {
        let (source, released) = Attached::new(pcm);
        self.sink.mixer().add(source);
        released
    }
}

#[derive(Default)]
pub(super) struct Retries(usize);

impl Retries {
    pub(super) async fn reopen<T>(
        &mut self,
        events: &mut Events,
        revision: u64,
        mut open: impl FnMut() -> Option<T>,
    ) -> Result<T, Failure> {
        events
            .send((revision, PlaybackEvent::Buffering(true)))
            .await
            .map_err(|_| "Плеер закрыт")?;
        // Share one budget across open failures and sinks that fail right after opening.
        for delay in [250, 500, 1_000].into_iter().skip(self.0) {
            self.0 += 1;
            tokio::time::sleep(Duration::from_millis(delay)).await;
            if let Some(device) = open() {
                return Ok(device);
            }
        }
        Err(Failure::OutputUnavailable)
    }
}

// Return the cursor, queued blocks and DSP state when the mixer drops its source.
// The callback never waits for the decoder or copies the sample buffers.
struct Attached {
    pcm: Option<Box<Pcm>>,
    release: Option<oneshot::Sender<Box<Pcm>>>,
}

impl Attached {
    fn new(pcm: Box<Pcm>) -> (Self, oneshot::Receiver<Box<Pcm>>) {
        let (release, released) = oneshot::channel();
        (
            Self {
                pcm: Some(pcm),
                release: Some(release),
            },
            released,
        )
    }
}

impl Drop for Attached {
    fn drop(&mut self) {
        if let (Some(pcm), Some(release)) = (self.pcm.take(), self.release.take()) {
            let _ = release.send(pcm);
        }
    }
}

impl Iterator for Attached {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        self.pcm.as_mut()?.next()
    }
}

impl Source for Attached {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> ChannelCount {
        self.pcm.as_ref().expect("attached PCM").channels
    }

    fn sample_rate(&self) -> SampleRate {
        self.pcm.as_ref().expect("attached PCM").rate
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }
}
