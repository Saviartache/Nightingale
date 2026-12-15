mod cache;
mod reader;
mod response;

use super::{PlaybackSource, worker::Interrupt};
use crate::network::{self, Filters, stream_url};
use cache::{Cache, Clip, MIN_CAPTURE, PREFIX, Prepared, Slot, Staged};
use reader::HttpReader;
use reqwest::{Client, Response, Url, header};
use response::Meta;
use std::sync::{Arc, atomic::AtomicBool};
use std::time::Duration;

#[cfg(test)]
#[path = "../../../../tests/core/engine/http.rs"]
mod tests;

#[cfg(test)]
#[path = "../../../../tests/core/engine/prefetch.rs"]
mod prefetch_tests;

#[derive(Clone)]
pub(super) struct Remote {
    client: Client,
    filters: Filters,
    cache: Cache,
}

impl std::fmt::Debug for Remote {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Remote").finish_non_exhaustive()
    }
}

impl Remote {
    pub fn new(client: Client, filters: Filters) -> Self {
        Self {
            client,
            filters,
            cache: Cache::default(),
        }
    }

    pub fn clear(&self) {
        self.cache.clear();
    }

    pub fn cancel_staged(&self) {
        self.cache.cancel_staged();
    }

    pub fn forget(&self, source: &PlaybackSource) {
        if let PlaybackSource::Direct(provider, url) | PlaybackSource::Preview(provider, url) =
            source
            && let Ok(url) = stream_url(url)
        {
            self.cache.slot(provider, url).forget();
        }
    }

    pub fn recording(&self, provider: &'static str, raw: &str) -> Option<Arc<[u8]>> {
        let clip = self.cache.slot(provider, stream_url(raw).ok()?).cached()?;
        (clip.meta.length == Some(clip.bytes.len() as u64)).then_some(clip.bytes)
    }

    pub(super) async fn checked(&self, provider: &'static str, raw: &str) -> Result<Url, String> {
        let url = stream_url(raw)?;
        if self.filters.enabled(provider) {
            if self.filters.refresh().await.is_err() {
                eprintln!(r#"{{"event":"filter_update_failed"}}"#);
            }
            if self
                .filters
                .blocked(provider, url.as_str(), url.as_str(), "media")
            {
                return Err("Поток заблокирован правилами фильтрации".into());
            }
        }
        Ok(url)
    }

    pub fn open(
        &self,
        mut interrupt: Interrupt,
        provider: &'static str,
        raw: &str,
        failed: Arc<AtomicBool>,
    ) -> Result<HttpReader, String> {
        let url = interrupt.wait(self.checked(provider, raw))??;
        let slot = self.cache.slot(provider, url);
        self.reader(interrupt, slot, failed)
    }

    fn reader(
        &self,
        mut interrupt: Interrupt,
        slot: Slot,
        failed: Arc<AtomicBool>,
    ) -> Result<HttpReader, String> {
        let client = self.client.clone();
        let staged = slot.take_staged();
        if let Some(clip) = slot.cached() {
            return Ok(HttpReader::cached(interrupt, client, slot, clip, failed));
        }
        let stream = match staged {
            Some(stream) => stream,
            None => Staged {
                response: interrupt.wait(self.request(slot.url()))??,
                pending: Vec::new(),
            },
        };
        HttpReader::from_response(interrupt, client, slot, stream, failed)
    }

    async fn request(&self, url: &Url) -> Result<Response, String> {
        let request = self
            .client
            .get(url.clone())
            .header(header::ACCEPT_ENCODING, "identity");
        let response = network::get(request)
            .await
            .map_err(|_| "Не удалось открыть аудиопоток")?;
        if response.url() != url {
            return Err("Перенаправление потока запрещено".into());
        }
        Ok(response)
    }

    pub async fn prefetch(&self, provider: &'static str, raw: &str) -> Result<(), String> {
        let url = self.checked(provider, raw).await?;
        let slot = self.cache.slot(provider, url);
        tokio::time::timeout(Duration::from_secs(12), self.warm(slot))
            .await
            .map_err(|_| "Истекло время предзагрузки")?
    }

    async fn warm(&self, mut slot: Slot) -> Result<(), String> {
        if slot.cached().is_some() || slot.staged() {
            return Ok(());
        }
        let mut response = self.request(slot.url()).await?;
        let meta = Meta::read(&response)?;
        let Some(target) = meta.target() else {
            let pending = chunk(&mut response).await?;
            slot.stage(Prepared::Stream(Staged { response, pending }));
            return Ok(());
        };
        let mut bytes = Vec::with_capacity(target);
        while bytes.len() < target {
            let chunk = response
                .chunk()
                .await
                .map_err(|_| "Сбой предзагрузки")?
                .ok_or("Неполная аудиозапись")?;
            let take = chunk.len().min(target - bytes.len());
            bytes.extend_from_slice(&chunk[..take]);
            if (MIN_CAPTURE..target).contains(&bytes.len()) && meta.resumable() {
                if slot.stage(Prepared::Prefix(meta, bytes)) {
                    return complete(slot, response, target).await;
                }
                return Ok(());
            }
        }
        slot.save(Clip {
            meta,
            bytes: bytes.into(),
        });
        Ok(())
    }
}

async fn complete(slot: Slot, mut response: Response, target: usize) -> Result<(), String> {
    while let Ok(Some(chunk)) = response.chunk().await {
        if !slot.append(&chunk, target) {
            return Ok(());
        }
    }
    slot.discard();
    Err("Неполная аудиозапись".into())
}

async fn chunk(response: &mut Response) -> Result<Vec<u8>, String> {
    let bytes = response
        .chunk()
        .await
        .map_err(|_| "Сбой предзагрузки")?
        .filter(|chunk| !chunk.is_empty() && chunk.len() <= PREFIX)
        .ok_or("Недопустимый размер блока аудиоданных")?;
    Ok(bytes.to_vec())
}
