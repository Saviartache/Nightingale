use super::{
    LocalMedia, PlaybackEvent, PlaybackSource,
    http::Remote,
    native::Request,
    output::{Device, Output},
    segments,
};
use futures::{SinkExt, channel::mpsc};
use rodio::{Decoder, Source};
use std::io::{BufReader, Read, Seek};
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU32, Ordering},
};
use std::time::Duration;
use tokio::{runtime::Handle, sync::watch};

#[cfg(all(test, feature = "catalog"))]
#[path = "../../../tests/core/engine/worker.rs"]
mod tests;

pub(super) trait Input: Read + Seek + Send + Sync {}
impl<T: Read + Seek + Send + Sync> Input for T {}

pub(super) fn probe_recording(reader: &mut dyn Input) -> std::io::Result<bool> {
    let mut header = [0; 36];
    reader.read_exact(&mut header)?;
    // Symphonia seeks outside the tag when an ID3v2 header has no payload.
    let start = if matches!(
        &header[..10],
        b"ID3\x04\0\0\0\0\0\0" | b"ID3\x03\0\0\0\0\0\0"
    ) {
        10
    } else {
        0
    };
    reader.seek_relative(start - header.len() as i64)?;
    Ok(header.starts_with(b"OggS") && header[26] == 1 && &header[28..] == b"OpusHead")
}

pub(super) struct Worker {
    pub runtime: Handle,
    pub media: Box<dyn LocalMedia>,
    pub remote: Remote,
    pub requests: watch::Receiver<Request>,
    pub events: mpsc::Sender<(u64, PlaybackEvent)>,
    pub sample_rate: Arc<AtomicU32>,
}

enum Decoded {
    Standard(Decoder<Box<dyn Input>>, bool),
    #[cfg(feature = "services")]
    Opus(Box<super::opus::Audio>),
}

#[derive(Clone)]
pub(super) struct Interrupt {
    pub(super) runtime: Handle,
    requests: watch::Receiver<Request>,
    revision: u64,
}

impl Interrupt {
    pub fn new(runtime: Handle, requests: watch::Receiver<Request>, revision: u64) -> Self {
        Self {
            runtime,
            requests,
            revision,
        }
    }

    // Called only on the decoder thread. A replacement track, seek or stop
    // cancels pending HTTP and device operations using the caller's runtime.
    pub fn wait<F: Future>(&mut self, work: F) -> Result<F::Output, String> {
        self.runtime.block_on(async {
            tokio::select! {
                biased;
                _ = self.requests.wait_for(|q| q.revision != self.revision) =>
                    Err("Воспроизведение прервано".into()),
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
    seekable: bool,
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
    if !seekable && request.seek_after.is_none() {
        return Ok(0);
    }
    decoder
        .try_seek(Duration::from_millis(start))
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
                let event = match self.play(source, &request, &mut interrupt, device.take()) {
                    Ok(finished) => {
                        device = Some(finished);
                        PlaybackEvent::Ended
                    }
                    Err(error) => {
                        if self.requests.borrow().revision == revision {
                            self.remote.forget(source);
                        }
                        PlaybackEvent::Failed(error)
                    }
                };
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
    ) -> Result<Device, String> {
        if let Some(deadline) = request.seek_after {
            interrupt.wait(async { tokio::time::sleep_until(deadline.into()).await })?;
        }
        let failed = Arc::new(AtomicBool::new(false));
        let device = if let PlaybackSource::Pcm(stream) = source {
            let audio = super::stream::Audio::open(
                stream,
                request.position,
                interrupt.clone(),
                failed.clone(),
            )?;
            self.render(source, request, interrupt, previous, audio, true)?
        } else {
            match self.decode(source, request, interrupt.clone(), failed.clone())? {
                Decoded::Standard(decoder, seekable) => {
                    self.render(source, request, interrupt, previous, decoder, seekable)?
                }
                #[cfg(feature = "services")]
                Decoded::Opus(decoder) => {
                    self.render(source, request, interrupt, previous, *decoder, true)?
                }
            }
        };
        if failed.load(Ordering::Relaxed) {
            return Err("Соединение с источником прервано".into());
        }
        Ok(device)
    }

    fn render(
        &mut self,
        source: &PlaybackSource,
        request: &Request,
        interrupt: &mut Interrupt,
        previous: Option<Device>,
        mut decoder: impl Source,
        seekable: bool,
    ) -> Result<Device, String> {
        let duration = duration_ms(source, decoder.total_duration());
        let timeline = match duration {
            0 => request.duration_hint,
            ms => ms,
        };
        let start = position_decoder(&mut decoder, source, request, duration, seekable)?;
        let sample_rate = decoder.sample_rate().get();
        let rate = u64::from(decoder.channels().get()) * u64::from(sample_rate);
        let revision = request.revision;
        let mut output = Output::open(&mut decoder, self.requests.clone(), revision, previous)?;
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
            block = interrupt.wait(output.consumed())??;
            // These are the original interleaved samples, unaffected by speed, gain or EQ.
            request
                .signal
                .record(start, samples, rate, timeline, &block);
            samples += block.len() as u64;
        }
        Ok(output.device)
    }

    fn decode(
        &self,
        source: &PlaybackSource,
        request: &Request,
        interrupt: Interrupt,
        failed: Arc<AtomicBool>,
    ) -> Result<Decoded, String> {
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
                .map(|decoder| Decoded::Standard(decoder, true));
            }
            PlaybackSource::Local(path) => {
                let file = self.media.open_audio(path)?;
                let length = file.metadata().map_err(|e| e.to_string())?.len();
                (Box::new(BufReader::new(file)), Some(length))
            }
            PlaybackSource::Segments(source) => {
                let mut reader =
                    segments::Reader::open(&self.remote, interrupt, source, failed.clone())?;
                reader.prime()?;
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
        if !matches!(source, PlaybackSource::Segments(_))
            && len.is_some_and(|n| n >= 36)
            && probe_recording(reader.as_mut())
                .map_err(|_| "Не удалось прочитать заголовок аудио")?
        {
            #[cfg(feature = "services")]
            return super::opus::Audio::open(reader, failed).map(Decoded::Opus);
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
            .map(|decoder| Decoded::Standard(decoder, len.is_some()))
            .map_err(|error| format!("Не удалось декодировать аудио · {error}"))
    }
}
