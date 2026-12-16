mod window;

use super::{AudioSource, abr, page, stream, transfer, ump};
use crate::core::{Chunk, PlaybackSource, SegmentError, SegmentSource, Segments};
use base64::prelude::{BASE64_URL_SAFE, BASE64_URL_SAFE_NO_PAD, Engine};
use futures::future::BoxFuture;
use reqwest::{Client, Url, header};
use serde_json::Value;
use std::sync::atomic::{AtomicU64, Ordering};
use std::{sync::Arc, time::Duration};
use tokio::sync::Mutex;
use window::Window;

#[cfg(test)]
#[path = "../../../../tests/plugins/providers/youtube/sabr.rs"]
mod tests;

const INVALID: &str = "YouTube не предоставил параметры аудиопотока SABR";
const UNAVAILABLE: &str = "Сервер YouTube не предоставил запрошенный фрагмент аудио";
const MAX_RESPONSE: usize = 8 * 1024 * 1024;
const WEB: u32 = 1;
const AAC: u32 = 140;
const UMP: &str = "application/vnd.yt-ump";

fn is_ump(content_type: &str) -> bool {
    content_type
        .split(';')
        .next()
        .is_some_and(|mime| mime.trim().eq_ignore_ascii_case(UMP))
}

struct Audio {
    client: Client,
    url: Url,
    recording: stream::Recording,
    client_version: String,
    modified: u64,
    config: Vec<u8>,
    size: u64,
    duration: u64,
    sequence: AtomicU64,
    window: Mutex<Window>,
}

fn config(data: &Value) -> Option<Vec<u8>> {
    let encoded = data["playerConfig"]["mediaCommonConfig"]["mediaUstreamerRequestConfig"]
        ["videoPlaybackUstreamerConfig"]
        .as_str()
        .filter(|s| (1..=64 * 1024).contains(&s.len()))?;
    BASE64_URL_SAFE_NO_PAD
        .decode(encoded)
        .or_else(|_| BASE64_URL_SAFE.decode(encoded))
        .ok()
}

pub(super) fn source(client: Client, data: &Value) -> Result<AudioSource, String> {
    let streams = stream::streaming_data(data)?;
    let url = streams["serverAbrStreamingUrl"]
        .as_str()
        .and_then(stream::cdn)
        .ok_or(INVALID)?;
    let format = streams["adaptiveFormats"]
        .as_array()
        .ok_or(INVALID)?
        .iter()
        .take(256)
        .find(|item| item["itag"] == AAC && stream::aac(item))
        .ok_or(INVALID)?;
    let number = |name: &str| {
        format[name]
            .as_str()
            .and_then(|v| v.parse::<u64>().ok())
            .filter(|n| *n > 0)
    };
    let rate = stream::bitrate(format).ok_or(INVALID)?;
    let audio = Audio {
        client,
        url,
        recording: stream::Recording::new(
            data["videoDetails"]["videoId"].as_str().ok_or(INVALID)?,
            format,
            b"sabr",
        )
        .ok_or(INVALID)?,
        client_version: page::version(data).ok_or(INVALID)?.to_owned(),
        config: config(data).ok_or(INVALID)?,
        modified: number("lastModified").ok_or(INVALID)?,
        size: number("contentLength")
            .filter(|s| *s <= crate::storage::MAX_BYTES)
            .ok_or(INVALID)?,
        duration: number("approxDurationMs")
            .filter(|n| *n <= i64::MAX as u64)
            .ok_or(INVALID)?,
        sequence: AtomicU64::new(0),
        window: Mutex::default(),
    };
    Ok(AudioSource {
        download: Some(audio.url.to_string()),
        playback: PlaybackSource::Segments(Segments(Arc::new(audio))),
        format: "m4a".into(),
        quality: format!("{rate} кбит/с"),
    })
}

impl Audio {
    async fn request(&self, ms: u64, state: abr::State) -> Result<Vec<ump::Segment>, SegmentError> {
        let body = abr::audio(
            AAC,
            self.modified,
            WEB,
            &self.client_version,
            ms,
            &self.config,
            state,
        )?;
        transfer::retry(|| self.receive(&body)).await
    }

    async fn receive(&self, body: &[u8]) -> Result<Vec<ump::Segment>, SegmentError> {
        let mut url = self.url.clone();
        for _ in 0..3 {
            let rn = self.sequence.fetch_add(1, Ordering::Relaxed);
            url.query_pairs_mut().append_pair("rn", &rn.to_string());
            let request = self
                .client
                .post(url)
                .header(header::CONTENT_TYPE, "application/x-protobuf")
                .header(header::ACCEPT, UMP)
                .header(header::ACCEPT_ENCODING, "identity")
                .timeout(Duration::from_secs(20))
                .body(body.to_vec());
            let mut response = transfer::send(request).await?;
            if !response
                .headers()
                .get(header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .is_some_and(is_ump)
            {
                return Err(UNAVAILABLE.into());
            }
            let mut parser = ump::Parser::for_track(&self.recording.video, self.modified);
            let mut bytes = 0;
            let mut segments = Vec::new();
            while let Some(chunk) = response.chunk().await.map_err(transfer::transport)? {
                bytes += chunk.len();
                if bytes > MAX_RESPONSE {
                    return Err(INVALID.into());
                }
                segments.extend(parser.push(&chunk)?);
            }
            parser.finish()?;
            if let Some(redirect) = parser.redirect() {
                url = stream::cdn(redirect).ok_or(INVALID)?;
                continue;
            }
            if segments.is_empty() {
                return Err(UNAVAILABLE.into());
            }
            return Ok(segments);
        }
        Err(UNAVAILABLE.into())
    }

    async fn read(&self, position: u64) -> Result<Chunk, SegmentError> {
        if position >= self.size {
            return Err(UNAVAILABLE.into());
        }
        let mut window = self.window.lock().await;
        if let Some(chunk) = window.get(position, self.size) {
            return Ok(chunk);
        }
        for _ in 0..3 {
            let (time, state) = window.request(position, self.size, self.duration);
            let segments = self.request(time, state).await?;
            window.replace(segments, self.size)?;
            if let Some(chunk) = window.get(position, self.size) {
                return Ok(chunk);
            }
        }
        Err(UNAVAILABLE.into())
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
        Some(self.duration)
    }

    fn version(&self) -> Option<&str> {
        Some(&self.recording.version)
    }

    fn refresh(&self) -> Option<BoxFuture<'_, Result<Segments, String>>> {
        Some(Box::pin(self.recording.refresh(&self.client, self)))
    }

    fn chunk(&self, position: u64) -> BoxFuture<'_, Result<Chunk, SegmentError>> {
        Box::pin(self.read(position))
    }
}
