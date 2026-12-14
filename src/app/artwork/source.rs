use super::{ProviderRegistry, Storage, Track, decode, local_artwork};
use reqwest::{Client, Url};
use std::io::Read;
use std::time::Duration;
use tokio::sync::Semaphore;

const MAX_BYTES: usize = 8 * 1024 * 1024;
static DECODERS: Semaphore = Semaphore::const_new(2);

pub(super) enum Source {
    File(String),
    Remote { normal: Url, high: Option<Url> },
}

impl Source {
    pub(super) fn resolve(
        providers: &ProviderRegistry,
        track: &Track,
        large: bool,
    ) -> Option<Self> {
        if let Some(path) = local_artwork(track) {
            return Some(Self::File(path.to_owned()));
        }
        let provider = providers.find(&track.provider)?;
        let url = |high| {
            provider
                .cover_url(&track.source_id, high)
                .and_then(|raw| providers.artwork_url(provider.id(), &raw))
        };
        let normal = url(false)
            .or_else(|| providers.artwork_url(provider.id(), track.artwork.as_deref()?))?;
        let high = large.then(|| url(true)).flatten().filter(|v| v != &normal);
        Some(Self::Remote { normal, high })
    }

    pub(super) async fn read(
        self,
        storage: Storage,
        client: Client,
        large: bool,
    ) -> Option<decode::Decoded> {
        match self {
            Self::File(path) => {
                blocking(move || {
                    let file = std::fs::File::open(storage.media_path(&path).ok()?).ok()?;
                    let mut data = Vec::new();
                    file.take(MAX_BYTES as u64 + 1)
                        .read_to_end(&mut data)
                        .ok()?;
                    if data.len() > MAX_BYTES {
                        return None;
                    }
                    decode::image(&data, large, false)
                })
                .await
            }
            Self::Remote { normal, high } => {
                if let Some(url) = high
                    && let Some(image) = remote(&client, url, large).await
                {
                    return Some(image);
                }
                remote(&client, normal, large).await
            }
        }
    }
}

async fn blocking(
    decode: impl FnOnce() -> Option<decode::Decoded> + Send + 'static,
) -> Option<decode::Decoded> {
    // Holding the slot inside the worker bounds uncancellable decodes during fast scrolling.
    let permit = DECODERS.acquire().await.ok()?;
    tokio::task::spawn_blocking(move || {
        let _slot = permit;
        decode()
    })
    .await
    .ok()
    .flatten()
}

async fn remote(client: &Client, url: Url, large: bool) -> Option<decode::Decoded> {
    let mut response = client
        .get(url)
        .timeout(Duration::from_secs(8))
        .send()
        .await
        .ok()?;
    let len = response.content_length().unwrap_or_default();
    if !response.status().is_success() || len > MAX_BYTES as u64 {
        return None;
    }
    let mut bytes = Vec::with_capacity(len as usize);
    while let Some(chunk) = response.chunk().await.ok()? {
        if bytes.len() + chunk.len() > MAX_BYTES {
            return None;
        }
        bytes.extend_from_slice(&chunk);
    }
    blocking(move || decode::image(&bytes, large, true)).await
}
