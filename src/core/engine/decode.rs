use super::{
    LocalMedia, PlaybackSource, fragments, http::Remote, interrupt::Interrupt, request::Request,
    segments,
};
use rodio::{Decoder, Source};
use std::io::{BufReader, Read, Seek};
use std::sync::{Arc, atomic::AtomicBool};
use std::time::Duration;

#[cfg(all(test, feature = "catalog"))]
#[path = "../../../tests/core/engine/decode.rs"]
mod tests;

pub(super) trait Input: Read + Seek + Send + Sync {}
impl<T: Read + Seek + Send + Sync> Input for T {}

// The time represented by the decoder's first sample, or None for forward-only input.
type Decoded = (Decoder<Box<dyn Input>>, Option<Duration>);

pub(super) fn skip_empty_id3(reader: &mut dyn Input) -> std::io::Result<()> {
    let mut header = [0; 10];
    reader.read_exact(&mut header)?;
    // Symphonia seeks outside the tag when an ID3v2 header has no payload.
    if !matches!(&header, b"ID3\x04\0\0\0\0\0\0" | b"ID3\x03\0\0\0\0\0\0") {
        reader.seek_relative(-(header.len() as i64))?;
    }
    Ok(())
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

pub(super) fn position_decoder(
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

pub(super) fn open(
    media: &dyn LocalMedia,
    remote: &Remote,
    source: &PlaybackSource,
    request: &Request,
    interrupt: Interrupt,
    failed: Arc<AtomicBool>,
) -> Result<Decoded, String> {
    let mut origin = Duration::ZERO;
    let (mut reader, len): (Box<dyn Input>, Option<u64>) = match source {
        PlaybackSource::Pcm(_) => return Err("Поток уже декодирован".into()),
        PlaybackSource::Fragments(stream) => {
            return fragments::decode(remote, interrupt, stream, request.position, failed)
                .map(|decoder| (decoder, None));
        }
        PlaybackSource::Local(path) => {
            let file = media.open_audio(path)?;
            let length = file.metadata().map_err(|e| e.to_string())?.len();
            (Box::new(BufReader::new(file)), Some(length))
        }
        PlaybackSource::Segments(source) => {
            let mut reader = segments::Reader::open(remote, interrupt, source, failed)?;
            origin = reader.prime(request.position)?;
            let length = reader.byte_len();
            (Box::new(reader), Some(length))
        }
        PlaybackSource::Preview(..) => return Err(crate::core::FULL_TRACK_REQUIRED.into()),
        PlaybackSource::Direct(provider, url) => {
            let (reader, len) = remote.open(interrupt, provider, url, &request.http, failed)?;
            if len.is_some() && !request.http.attached() {
                // Keep the probe bytes on non-cacheable responses without a second HTTP range.
                (Box::new(BufReader::new(reader)), len)
            } else {
                (reader, len)
            }
        }
    };
    let segmented = matches!(source, PlaybackSource::Segments(_));
    if !segmented && len.is_some_and(|n| n >= 10) {
        skip_empty_id3(reader.as_mut()).map_err(|_| "Не удалось прочитать заголовок аудио")?;
    }
    let mut builder = Decoder::builder().with_data(reader);
    if let Some(bytes) = len {
        builder = builder.with_byte_len(bytes);
    }
    // Symphonia otherwise scans every MP4 fragment before decoding the first sample.
    if segmented {
        builder = builder.with_seekable(false);
    }
    builder
        .build()
        .map(|decoder| (decoder, len.map(|_| origin)))
        .map_err(|error| format!("Не удалось декодировать аудио · {error}"))
}
