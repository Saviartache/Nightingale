use super::{stream::Recording, transfer};
use crate::core::{Chunk, PlaybackSource, SegmentError, SegmentSource, Segments};
use futures::future::BoxFuture;
use reqwest::{Client, Response, StatusCode, Url, header};
use std::ops::Range;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::OnceCell;

#[cfg(test)]
#[path = "../../../../tests/plugins/providers/ranges.rs"]
mod tests;

const PREFIX: u64 = 32 * 1024;
const INITIAL_BUFFER: u64 = 128 * 1024;
const BLOCK: u64 = 512 * 1024;
const INVALID: &str = "YouTube вернул неверный фрагмент аудиодорожки";

struct Audio {
    client: Client,
    url: Url,
    size: u64,
    duration: Option<u64>,
    recording: Option<Recording>,
    prefix: OnceCell<Chunk>,
}

pub(super) fn playback(
    client: &Client,
    url: Url,
    size: u64,
    duration: Option<u64>,
    recording: Option<Recording>,
) -> PlaybackSource {
    PlaybackSource::Segments(Segments(Arc::new(Audio {
        client: client.clone(),
        url,
        size,
        duration,
        recording,
        prefix: OnceCell::new(),
    })))
}

fn bounds(position: u64, size: u64) -> Option<Range<u64>> {
    if position >= size {
        return None;
    }
    if position < PREFIX {
        return Some(0..PREFIX.min(size));
    }
    // Let the decoder consume the prefix while a smaller second range fills.
    if position < INITIAL_BUFFER {
        return Some(PREFIX..INITIAL_BUFFER.min(size));
    }
    let start = position - (position - INITIAL_BUFFER) % BLOCK;
    Some(start..start.saturating_add(BLOCK).min(size))
}

impl Audio {
    async fn read(&self, position: u64) -> Result<Chunk, SegmentError> {
        let range = bounds(position, self.size).ok_or(INVALID)?;
        if range.start == 0 {
            return self
                .prefix
                .get_or_try_init(|| self.fetch(range))
                .await
                .cloned();
        }
        self.fetch(range).await
    }

    async fn fetch(&self, range: Range<u64>) -> Result<Chunk, SegmentError> {
        transfer::retry(|| self.attempt(&range)).await
    }

    async fn attempt(&self, range: &Range<u64>) -> Result<Chunk, SegmentError> {
        let request = self
            .client
            .get(self.url.clone())
            .header(header::ACCEPT_ENCODING, "identity")
            .header(
                header::RANGE,
                format!("bytes={}-{}", range.start, range.end - 1),
            )
            .timeout(Duration::from_secs(18));
        let mut response = transfer::send(request).await?;
        self.validate(&response, range)?;
        let length = (range.end - range.start) as usize;
        let mut data = Vec::with_capacity(length);
        while let Some(bytes) = response.chunk().await.map_err(transfer::transport)? {
            if bytes.len() > length - data.len() {
                return Err(INVALID.into());
            }
            data.extend_from_slice(&bytes);
        }
        if data.len() != length {
            return Err(SegmentError::Interrupted(INVALID.into()));
        }
        if range.start == 0 && data.get(4..8) != Some(b"ftyp") {
            return Err(INVALID.into());
        }
        Ok(Chunk {
            offset: range.start,
            data: data.into(),
        })
    }

    fn validate(&self, response: &Response, range: &Range<u64>) -> Result<(), String> {
        let headers = response.headers();
        let status = response.status();
        let exact = match status {
            StatusCode::PARTIAL_CONTENT => {
                let expected = format!("bytes {}-{}/{}", range.start, range.end - 1, self.size);
                headers
                    .get(header::CONTENT_RANGE)
                    .is_some_and(|v| v == &expected)
            }
            StatusCode::OK => range.start == 0 && range.end == self.size,
            _ => false,
        };
        let audio = headers
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.split(';').next())
            .is_some_and(|v| v.trim().eq_ignore_ascii_case("audio/mp4"));
        if !exact
            || !audio
            || response.url() != &self.url
            || headers
                .get_all(header::CONTENT_ENCODING)
                .iter()
                .any(|v| v != "identity")
            || response
                .content_length()
                .is_some_and(|n| n != range.end - range.start)
        {
            return Err(INVALID.into());
        }
        Ok(())
    }
}

impl SegmentSource for Audio {
    fn provider(&self) -> &'static str {
        "youtube"
    }

    fn url(&self) -> &str {
        self.url.as_str()
    }

    fn size(&self) -> u64 {
        self.size
    }

    fn duration_ms(&self) -> Option<u64> {
        self.duration
    }

    fn version(&self) -> Option<&str> {
        Some(&self.recording.as_ref()?.version)
    }

    fn refresh(&self) -> Option<BoxFuture<'_, Result<Segments, String>>> {
        let recording = self.recording.as_ref()?;
        Some(Box::pin(recording.refresh(&self.client, self)))
    }

    fn chunk(&self, position: u64) -> BoxFuture<'_, Result<Chunk, SegmentError>> {
        Box::pin(self.read(position))
    }
}
