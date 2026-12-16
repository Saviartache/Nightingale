use super::{
    LocalMedia, PlaybackEvent, PlaybackSource,
    http::Remote,
    native::Request,
    output::{Device, Output},
    segments,
};
use crate::core::SegmentError;
use futures::{SinkExt, channel::mpsc};
use rodio::{Decoder, Source};
use std::io::{BufReader, Read, Seek};
use std::sync::{
    Arc, OnceLock,
    atomic::{AtomicBool, AtomicU32, Ordering},
};
use std::time::Duration;
use tokio::{runtime::Handle, sync::watch};

#[cfg(all(test, feature = "catalog"))]
#[path = "../../../tests/core/engine/worker.rs"]
mod tests;

pub(super) trait Input: Read + Seek + Send + Sync {}
impl<T: Read + Seek + Send + Sync> Input for T {}

pub(super) fn skip_empty_id3(reader: &mut dyn Input) -> std::io::Result<()> {
    let mut header = [0; 10];
    reader.read_exact(&mut header)?;
    // Symphonia seeks outside the tag when an ID3v2 header has no payload.
    if !matches!(&header, b"ID3\x04\0\0\0\0\0\0" | b"ID3\x03\0\0\0\0\0\0") {
        reader.seek_relative(-(header.len() as i64))?;
    }
    Ok(())
}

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

// The time represented by the decoder's first sample, or None for forward-only input.
type Decoded = (Decoder<Box<dyn Input>>, Option<Duration>);

#[derive(Clone)]
pub(super) struct Interrupt {
    pub(super) runtime: Handle,
    // The decoder may turn a failed Read into EOF. Keep the cause for this revision.
    pub(super) segment_error: Arc<OnceLock<SegmentError>>,
    requests: watch::Receiver<Request>,
    revision: u64,
    cancel: Option<watch::Receiver<()>>,
}

impl Interrupt {
    pub fn new(runtime: Handle, requests: watch::Receiver<Request>, revision: u64) -> Self {
        Self {
            runtime,
            segment_error: Arc::default(),
            requests,
            revision,
            cancel: None,
        }
    }

    pub fn cancel_on_drop(&mut self) -> watch::Sender<()> {
        let (sender, receiver) = watch::channel(());
        self.cancel = Some(receiver);
        sender
    }

    pub fn started_at_zero(&self) -> bool {
        self.requests.borrow().position == 0
    }

    // Called only on the decoder thread. A replacement track, seek or stop
    // cancels pending HTTP and device operations using the caller's runtime.
    pub fn wait<F: Future>(&mut self, work: F) -> Result<F::Output, String> {
        self.runtime.block_on(async {
            tokio::select! {
                biased;
                _ = self.requests.wait_for(|q| q.revision != self.revision) =>
                    Err("Воспроизведение прервано".into()),
                _ = async { self.cancel.as_mut().unwrap().changed().await }, if self.cancel.is_some() =>
                    Err("Предпросмотр отменён".into()),
                value = work => Ok(value),
            }
        })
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

pub(super) fn duration_ms(source: &PlaybackSource, decoded: Option<Duration>) -> u64 {
    if let PlaybackSource::Fragments(stream) = source {
        return stream.0.duration_ms();
    }
    if let Some(duration) = decoded.filter(|d| !d.is_zero()) {
        return duration.as_millis() as u64;
    }
    match source {
        PlaybackSource::Segments(stream) => stream.0.duration_ms().unwrap_or_default(),
        _ => 0,
    }
}

fn position_decoder(
    decoder: &mut impl Source,
    source: &PlaybackSource,
    request: &Request,
    duration: u64,
    origin: Option<Duration>,
) -> Result<u64, &'static str> {
    let start = request.position;
    if start == 0 || (duration > 0 && start >= duration) {
        return Ok(0);
    }
    if matches!(
        source,
        PlaybackSource::Fragments(_) | PlaybackSource::Pcm(_)
    ) {
        return Ok(start);
    }
    // Keep a forward-only stream at the first sample on open. Explicit seeks still
    // go through the decoder, which may support skipping forward.
    if origin.is_none() && request.seek_after.is_none() {
        return Ok(0);
    }
    let relative = Duration::from_millis(start).saturating_sub(origin.unwrap_or_default());
    if relative.is_zero() {
        return Ok(start);
    }
    decoder
        .try_seek(relative)
        .map_err(|_| "Перемотка недоступна для этого источника")?;
    Ok(start)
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
                let failed = Arc::new(AtomicBool::new(false));
                let result = self.play(source, &request, &mut interrupt, device.take(), &failed);
                let event = match (result, interrupt.segment_error.get()) {
                    (Err(Failure::OutputUnavailable), _) => PlaybackEvent::OutputUnavailable,
                    (_, Some(SegmentError::Interrupted(_))) => PlaybackEvent::Interrupted,
                    (_, Some(error)) => PlaybackEvent::Failed(error.to_string()),
                    _ if failed.load(Ordering::Relaxed) => PlaybackEvent::Interrupted,
                    (Ok(finished), None) => {
                        device = Some(finished);
                        PlaybackEvent::Ended
                    }
                    (Err(Failure::Audio(error)), None) => PlaybackEvent::Failed(error),
                };
                if device.is_none()
                    && event != PlaybackEvent::OutputUnavailable
                    && self.requests.borrow().revision == revision
                {
                    self.remote.forget(source);
                }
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
            let audio = super::stream::Audio::open(
                stream,
                request.position,
                interrupt.clone(),
                failed.clone(),
            )?;
            self.render(source, request, interrupt, previous, audio, None)
        } else {
            let (decoder, origin) =
                self.decode(source, request, interrupt.clone(), failed.clone())?;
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
        let duration = duration_ms(source, decoder.total_duration());
        let timeline = match duration {
            0 => request.duration_hint,
            ms => ms,
        };
        let start = position_decoder(&mut decoder, source, request, duration, origin)?;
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
        interrupt
            .wait(
                self.events
                    .send((revision, PlaybackEvent::Started(duration))),
            )?
            .map_err(|_| "Плеер закрыт")?;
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
            interrupt
                .wait(
                    self.events
                        .send((revision, PlaybackEvent::Position(position))),
                )?
                .map_err(|_| "Плеер закрыт")?;
        }
        output.device.ok_or(Failure::OutputUnavailable)
    }

    fn decode(
        &self,
        source: &PlaybackSource,
        request: &Request,
        interrupt: Interrupt,
        failed: Arc<AtomicBool>,
    ) -> Result<Decoded, String> {
        let mut origin = Duration::ZERO;
        let (mut reader, len): (Box<dyn Input>, Option<u64>) = match source {
            PlaybackSource::Pcm(_) => return Err("Поток уже декодирован".into()),
            PlaybackSource::Fragments(stream) => {
                return super::fragments::decode(
                    &self.remote,
                    interrupt,
                    stream,
                    request.position,
                    failed,
                )
                .map(|decoder| (decoder, None));
            }
            PlaybackSource::Local(path) => {
                let file = self.media.open_audio(path)?;
                let length = file.metadata().map_err(|e| e.to_string())?.len();
                (Box::new(BufReader::new(file)), Some(length))
            }
            PlaybackSource::Segments(source) => {
                let mut reader =
                    segments::Reader::open(&self.remote, interrupt, source, failed.clone())?;
                origin = reader.prime(request.position)?;
                let length = reader.byte_len();
                (Box::new(reader), Some(length))
            }
            PlaybackSource::Preview(..) => return Err(crate::core::FULL_TRACK_REQUIRED.into()),
            PlaybackSource::Direct(provider, url) => {
                let (reader, len) =
                    self.remote
                        .open(interrupt, provider, url, &request.http, failed.clone())?;
                if len.is_some() && !request.http.attached() {
                    // Keep the probe bytes on non-cacheable responses without a second HTTP range.
                    (Box::new(BufReader::new(reader)), len)
                } else {
                    (reader, len)
                }
            }
        };
        if !matches!(source, PlaybackSource::Segments(_)) && len.is_some_and(|n| n >= 10) {
            skip_empty_id3(reader.as_mut()).map_err(|_| "Не удалось прочитать заголовок аудио")?;
        }
        let mut builder = Decoder::builder().with_data(reader);
        if let Some(bytes) = len {
            builder = builder.with_byte_len(bytes);
        }
        // Symphonia otherwise scans every MP4 fragment before decoding the first sample.
        if matches!(source, PlaybackSource::Segments(_)) {
            builder = builder.with_seekable(false);
        }
        builder
            .build()
            .map(|decoder| (decoder, len.map(|_| origin)))
            .map_err(|error| format!("Не удалось декодировать аудио · {error}"))
    }
}
