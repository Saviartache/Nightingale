mod manifest;

#[cfg(test)]
#[path = "../../../../tests/plugins/providers/soundcloud/hls.rs"]
mod tests;

use crate::config::network::soundcloud_hls;
use crate::core::{FragmentSource, Fragments, PlaybackSource};
use crate::network;
use futures::future::BoxFuture;
use manifest::Manifest;
use reqwest::{Client, StatusCode, Url, header};
use std::sync::{Arc, Weak};
use std::time::Duration;
use tokio::sync::{OnceCell, watch};

const INVALID: &str = "Некорректный плейлист HLS SoundCloud";
const CORRUPT: &str = "Некорректный фрагмент аудио SoundCloud";
const FAILED: &str = "Не удалось получить аудио SoundCloud";
const MANIFEST_LIMIT: usize = 2 * 1024 * 1024;
const INIT_LIMIT: usize = 256 * 1024;
const MEDIA_LIMIT: usize = 2 * 1024 * 1024;

pub(super) async fn source(
    client: &Client,
    playlist: Url,
    duration_ms: u64,
) -> Result<PlaybackSource, String> {
    if !allowed(&playlist, ".m3u8") {
        return Err(INVALID.into());
    }
    let data = fetch(client, &playlist, MANIFEST_LIMIT).await?;
    let text = std::str::from_utf8(&data).map_err(|_| INVALID)?;
    let manifest = Manifest::parse(&playlist, text, duration_ms)?;
    let stream = Stream::new(client.clone(), playlist, manifest);
    Ok(PlaybackSource::Fragments(Fragments(Arc::new(stream))))
}

fn allowed(url: &Url, suffix: &str) -> bool {
    url.as_str().len() <= 8192
        && url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.fragment().is_none()
        && url.path().ends_with(suffix)
        && url
            .domain()
            .is_some_and(|host| soundcloud_hls(host, url.path()))
}

type Recent = [Option<(usize, Weak<[u8]>)>; 2];

struct Stream {
    client: Client,
    playlist: Url,
    manifest: Manifest,
    prefix: [OnceCell<Arc<[u8]>>; 2],
    recent: watch::Sender<Recent>,
}

impl Stream {
    fn new(client: Client, playlist: Url, manifest: Manifest) -> Self {
        Self {
            client,
            playlist,
            manifest,
            prefix: Default::default(),
            recent: watch::Sender::new(Default::default()),
        }
    }

    async fn load(&self, index: usize) -> Result<Arc<[u8]>, String> {
        let url = self.manifest.url(index).ok_or(CORRUPT)?;
        let limit = if index == 0 { INIT_LIMIT } else { MEDIA_LIMIT };
        let bytes = fetch(&self.client, url, limit).await?;
        if !valid_mp4(&bytes, index == 0) {
            return Err(CORRUPT.into());
        }
        Ok(bytes.into())
    }

    fn publish(&self, index: usize, data: &Arc<[u8]>) {
        self.recent.send_modify(|parts| {
            parts[1] = parts[0].replace((index, Arc::downgrade(data)));
        });
    }
}

impl FragmentSource for Stream {
    fn provider(&self) -> &'static str {
        "soundcloud"
    }

    fn url(&self) -> &str {
        self.playlist.as_str()
    }

    fn duration_ms(&self) -> u64 {
        self.manifest.duration_ms
    }

    fn fragment_count(&self) -> usize {
        self.manifest.count()
    }

    fn fragment_at(&self, ms: u64) -> (usize, u64) {
        self.manifest.position(ms)
    }

    fn fragment(&self, index: usize) -> BoxFuture<'_, Result<Arc<[u8]>, String>> {
        Box::pin(async move {
            if let Some(slot) = self.prefix.get(index) {
                if index == 1 {
                    self.recent.send_replace(Default::default());
                }
                return slot.get_or_try_init(|| self.load(index)).await.cloned();
            }
            let data = self.load(index).await?;
            self.publish(index, &data);
            Ok(data)
        })
    }

    fn buffered_fragment(&self, index: usize) -> BoxFuture<'_, Option<Arc<[u8]>>> {
        Box::pin(async move {
            if let Some(slot) = self.prefix.get(index) {
                return slot.get().cloned();
            }
            if index >= self.fragment_count() {
                return None;
            }
            let mut receiver = self.recent.subscribe();
            let parts = receiver
                .wait_for(|parts| parts[0].as_ref().is_some_and(|(last, _)| *last >= index))
                .await
                .ok()?;
            // Never join disjoint media on a slow analyzer or after a seek.
            let (_, part) = parts.iter().flatten().find(|(i, _)| *i == index)?;
            part.upgrade()
        })
    }
}

async fn fetch(client: &Client, url: &Url, limit: usize) -> Result<Vec<u8>, String> {
    let request = client
        .get(url.clone())
        .header(header::ACCEPT_ENCODING, "identity")
        .timeout(Duration::from_secs(12));
    let mut response = network::get(request).await.map_err(|_| FAILED)?;
    if response.status() != StatusCode::OK {
        return Err(format!("SoundCloud · HTTP {}", response.status().as_u16()));
    }
    let length = response.content_length();
    if response.url() != url
        || length.is_some_and(|len| len == 0 || len > limit as u64)
        || response
            .headers()
            .get_all(header::CONTENT_ENCODING)
            .iter()
            .any(|value| value != "identity")
    {
        return Err(FAILED.into());
    }
    let mut bytes = Vec::with_capacity(length.unwrap_or_default() as usize);
    while let Some(chunk) = response.chunk().await.map_err(|_| FAILED)? {
        if chunk.len() > limit - bytes.len() {
            return Err(FAILED.into());
        }
        bytes.extend_from_slice(&chunk);
    }
    if bytes.is_empty() || length.is_some_and(|n| n != bytes.len() as u64) {
        return Err(FAILED.into());
    }
    Ok(bytes)
}

// Only complete, bounded top-level boxes may be concatenated for the decoder.
fn valid_mp4(mut bytes: &[u8], init: bool) -> bool {
    let mut ready = false;
    let mut complete = false;
    while let Some(header) = bytes.first_chunk::<8>() {
        let len = u32::from_be_bytes([header[0], header[1], header[2], header[3]]) as usize;
        if len < 8 || len > bytes.len() {
            return false;
        }
        match (&header[4..], init) {
            (b"ftyp", true) | (b"moof", false) if !ready && len > 8 => ready = true,
            (b"moov", true) | (b"mdat", false) if ready && len > 8 => {
                ready = false;
                complete = true;
            }
            (b"free" | b"skip" | b"styp" | b"sidx" | b"emsg" | b"prft", _) => {}
            _ => return false,
        }
        bytes = &bytes[len..];
    }
    bytes.is_empty() && complete && !ready
}
