use super::{
    LocalMedia, PlaybackEvent, PlaybackSource, decode,
    http::Remote,
    interrupt::Interrupt,
    output::{Device, Output},
    request::Request,
    stream,
};
use crate::core::SegmentError;
use futures::{SinkExt, channel::mpsc};
use rodio::Source;
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU32, Ordering},
};
use std::time::Duration;
use tokio::{runtime::Handle, sync::watch};

pub(super) struct Worker {
    pub runtime: Handle,
    pub media: Box<dyn LocalMedia>,
    pub remote: Remote,
    pub requests: watch::Receiver<Request>,
    pub events: mpsc::Sender<(u64, PlaybackEvent)>,
    pub sample_rate: Arc<AtomicU32>,
}

pub(super) enum Failure {
    Audio(String),
    OutputUnavailable,
}

impl From<String> for Failure {
    fn from(message: String) -> Self {
        Self::Audio(message)
    }
}

impl From<&str> for Failure {
    fn from(message: &str) -> Self {
        Self::Audio(message.into())
    }
}

pub(super) async fn successor(requests: &mut watch::Receiver<Request>, revision: u64) -> bool {
    let changed = requests.wait_for(|state| state.revision != revision);
    matches!(
        tokio::time::timeout(Duration::from_millis(350), changed).await,
        Ok(Ok(next)) if next.source.is_some()
            && next.seek_after.is_none()
            && next.revision == revision.wrapping_add(1)
    )
}

// A decoder can report a clean end after a failed read, so the recorded cause wins.
fn failure(
    result: &Result<Device, Failure>,
    segment: Option<&SegmentError>,
    interrupted: bool,
) -> Option<PlaybackEvent> {
    match (result, segment) {
        (Err(Failure::OutputUnavailable), _) => Some(PlaybackEvent::OutputUnavailable),
        (_, Some(SegmentError::Interrupted(_))) => Some(PlaybackEvent::Interrupted),
        (_, Some(error)) => Some(PlaybackEvent::Failed(error.to_string())),
        _ if interrupted => Some(PlaybackEvent::Interrupted),
        (Err(Failure::Audio(error)), None) => Some(PlaybackEvent::Failed(error.clone())),
        (Ok(_), None) => None,
    }
}

impl Worker {
    pub fn run(&mut self) {
        let mut device = None;
        loop {
            let request = self.requests.borrow_and_update().clone();
            if request.shutdown {
                return;
            }
            let revision = request.revision;
            if let Some(source) = request.source.as_deref() {
                let mut interrupt =
                    Interrupt::new(self.runtime.clone(), self.requests.clone(), revision);
                let (event, finished) =
                    self.attempt(source, &request, &mut interrupt, device.take());
                device = finished;
                self.sample_rate.store(0, Ordering::Relaxed);
                if matches!(
                    interrupt.wait(self.events.send((revision, event))),
                    Ok(Err(_))
                ) {
                    return;
                }
                if device.is_some()
                    && self
                        .runtime
                        .block_on(successor(&mut self.requests, revision))
                {
                    continue;
                }
            }
            device = None;
            let changed = self.requests.wait_for(|state| state.revision != revision);
            if self.runtime.block_on(changed).is_err() {
                return;
            }
        }
    }

    // Returns the open device only after a complete playback, for the next track.
    fn attempt(
        &mut self,
        source: &PlaybackSource,
        request: &Request,
        interrupt: &mut Interrupt,
        previous: Option<Device>,
    ) -> (PlaybackEvent, Option<Device>) {
        let failed = Arc::new(AtomicBool::new(false));
        let result = self.play(source, request, interrupt, previous, &failed);
        let cause = failure(
            &result,
            interrupt.segment_error.get(),
            failed.load(Ordering::Relaxed),
        );
        let Some(event) = cause else {
            return (PlaybackEvent::Ended, result.ok());
        };
        if event != PlaybackEvent::OutputUnavailable
            && self.requests.borrow().revision == request.revision
        {
            self.remote.forget(source);
        }
        (event, None)
    }

    fn play(
        &mut self,
        source: &PlaybackSource,
        request: &Request,
        interrupt: &mut Interrupt,
        previous: Option<Device>,
        failed: &Arc<AtomicBool>,
    ) -> Result<Device, Failure> {
        if let Some(deadline) = request.seek_after {
            interrupt.wait(async { tokio::time::sleep_until(deadline.into()).await })?;
        }
        if let PlaybackSource::Pcm(stream) = source {
            let audio =
                stream::Audio::open(stream, request.position, interrupt.clone(), failed.clone())?;
            self.render(source, request, interrupt, previous, audio, None)
        } else {
            let (decoder, origin) = decode::open(
                self.media.as_ref(),
                &self.remote,
                source,
                request,
                interrupt.clone(),
                failed.clone(),
            )?;
            self.render(source, request, interrupt, previous, decoder, origin)
        }
    }

    fn render(
        &mut self,
        source: &PlaybackSource,
        request: &Request,
        interrupt: &mut Interrupt,
        previous: Option<Device>,
        mut decoder: impl Source,
        origin: Option<Duration>,
    ) -> Result<Device, Failure> {
        let duration = decode::duration_ms(source, decoder.total_duration());
        let timeline = match duration {
            0 => request.duration_hint,
            ms => ms,
        };
        let start = decode::position_decoder(&mut decoder, source, request, duration, origin)?;
        let sample_rate = decoder.sample_rate().get();
        let rate = u64::from(decoder.channels().get()) * u64::from(sample_rate);
        let revision = request.revision;
        let mut output = Output::open(
            &mut decoder,
            self.requests.clone(),
            revision,
            previous,
            &mut self.events,
            interrupt,
        )?;
        self.sample_rate.store(sample_rate, Ordering::Relaxed);
        self.report(interrupt, revision, PlaybackEvent::Started(duration))?;
        let mut samples = 0u64;
        let mut block = Vec::new();
        while output.fill(&mut decoder, block)? {
            let position = start.saturating_add(samples * 1000 / rate);
            // Superseded position updates are expendable, transition events are not.
            if let Err(e) = self
                .events
                .try_send((revision, PlaybackEvent::Position(position)))
                && e.is_disconnected()
            {
                return Err("Плеер закрыт".into());
            }
            block = output.consumed(interrupt, &mut self.events, revision)?;
            // These are the original interleaved samples, unaffected by speed, gain or EQ.
            request
                .signal
                .record(start, samples, rate, timeline, &block);
            samples += block.len() as u64;
        }
        if interrupt.segment_error.get().is_some() {
            let position = start.saturating_add(samples * 1000 / rate);
            self.report(interrupt, revision, PlaybackEvent::Position(position))?;
        }
        output.device.ok_or(Failure::OutputUnavailable)
    }

    fn report(
        &mut self,
        interrupt: &mut Interrupt,
        revision: u64,
        event: PlaybackEvent,
    ) -> Result<(), Failure> {
        interrupt
            .wait(self.events.send((revision, event)))?
            .map_err(|_| "Плеер закрыт".into())
    }
}
