mod window;

use super::{AudioSource, TIMEOUT, abr, page, stream, ump};
use crate::core::{Chunk, PlaybackSource, SegmentSource, Segments};
use base64::prelude::{BASE64_URL_SAFE, BASE64_URL_SAFE_NO_PAD, Engine};
use futures::future::BoxFuture;
use reqwest::{Client, Url, header};
use serde_json::Value;
use std::sync::atomic::{AtomicU64, Ordering};
use std::{sync::Arc, time::Duration};
use tokio::sync::Mutex;
use window::Window;

#[cfg(test)]
#[path = "../../../../tests/plugins/providers/sabr.rs"]
mod tests;

const INVALID: &str = "YouTube не предоставил параметры аудиопотока SABR";
const UNAVAILABLE: &str = "Сервер YouTube не предоставил запрошенный фрагмент аудио";
const MAX_RESPONSE: usize = 8 * 1024 * 1024;
const WEB: u32 = 1;
const AAC: u32 = 140;

struct Audio {
    client: Client,
    url: Url,
    video: String,
    version: String,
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
        .find(|item| {
            item["itag"] == AAC
                && item["isDrc"] != true
                && item["audioTrack"]["audioIsDefault"] != false
                && item["mimeType"] == "audio/mp4; codecs=\"mp4a.40.2\""
                && !stream::protected(item)
        })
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
        video: data["videoDetails"]["videoId"]
            .as_str()
            .filter(|id| super::valid_id(id))
            .ok_or(INVALID)?
            .to_owned(),
        version: page::version(data).ok_or(INVALID)?.to_owned(),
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
    async fn request(&self, ms: u64, state: abr::State) -> Result<Vec<ump::Segment>, String> {
        let body = abr::audio(
            AAC,
            self.modified,
            WEB,
            &self.version,
            ms,
            &self.config,
            state,
        )?;
        let mut url = self.url.clone();
        for _ in 0..3 {
            let rn = self.sequence.fetch_add(1, Ordering::Relaxed);
            url.query_pairs_mut().append_pair("rn", &rn.to_string());
            let mut response = self
                .client
                .post(url)
                .header(header::CONTENT_TYPE, "application/x-protobuf")
                .header(header::ACCEPT, "application/vnd.yt-ump")
                .header(header::ACCEPT_ENCODING, "identity")
                .timeout(Duration::from_secs(20))
                .body(body.clone())
                .send()
                .await
                .map_err(|_| TIMEOUT)?;
            if !response.status().is_success() {
                return Err(format!(
                    "YouTube отклонил запрос аудио · HTTP {}",
                    response.status().as_u16()
                ));
            }
            if !response
                .headers()
                .get(header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .is_some_and(|s| s.split(';').next() == Some("application/vnd.yt-ump"))
            {
                return Err(UNAVAILABLE.into());
            }
            let mut parser = ump::Parser::for_track(&self.video, self.modified);
            let mut bytes = 0;
            let mut segments = Vec::new();
            while let Some(chunk) = response.chunk().await.map_err(|_| UNAVAILABLE)? {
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

    async fn read(&self, position: u64) -> Result<Chunk, String> {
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

    fn chunk(&self, position: u64) -> BoxFuture<'_, Result<Chunk, String>> {
        Box::pin(self.read(position))
    }
}
