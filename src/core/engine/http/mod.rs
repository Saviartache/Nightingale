mod buffer;
mod cache;
mod reader;
mod response;

use super::{
    MAX_RECORDING, PlaybackSource,
    worker::{Input, Interrupt},
};
use crate::network::{self, Filters, stream_url};
pub(super) use buffer::Session;
use buffer::Transfer;
pub(super) use cache::Clip;
use cache::{Cache, MIN_CAPTURE, PREFIX, Prepared, Slot, Staged};
use reader::HttpReader;
use reqwest::{Client, Response, Url, header};
use response::Meta;
use std::sync::{Arc, atomic::AtomicBool};
use std::time::Duration;

type AudioInput = (Box<dyn Input>, Option<u64>);

#[cfg(test)]
#[path = "../../../../tests/core/engine/http.rs"]
mod tests;

#[cfg(test)]
#[path = "../../../../tests/core/engine/prefetch.rs"]
mod prefetch_tests;

#[cfg(test)]
#[path = "../../../../tests/core/engine/http_buffer.rs"]
mod buffer_tests;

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

    pub fn session(&self, source: &PlaybackSource) -> Session {
        let session = Session::default();
        if let PlaybackSource::Direct(provider, url) | PlaybackSource::Preview(provider, url) =
            source
            && let Ok(url) = stream_url(url)
            && let Some(loading) = self.cache.slot(provider, url).loading()
        {
            session.attach(loading);
        }
        session
    }

    #[cfg(feature = "desktop")]
    pub fn cached(&self, provider: &'static str, raw: &str) -> bool {
        stream_url(raw)
            .ok()
            .and_then(|url| self.cache.slot(provider, url).cached())
            .is_some_and(|clip| clip.complete())
    }

    pub fn validate(&self, provider: &'static str, raw: &str) -> Result<Url, String> {
        let url = stream_url(raw)?;
        self.allow(provider, &url)?;
        Ok(url)
    }

    fn allow(&self, provider: &'static str, url: &Url) -> Result<(), String> {
        if self
            .filters
            .blocked(provider, url.as_str(), url.as_str(), "media")
        {
            return Err("Поток заблокирован правилами фильтрации".into());
        }
        Ok(())
    }

    pub(super) async fn checked(&self, provider: &'static str, raw: &str) -> Result<Url, String> {
        let url = stream_url(raw)?;
        self.refresh(provider).await;
        self.allow(provider, &url)?;
        Ok(url)
    }

    async fn refresh(&self, provider: &'static str) {
        if self.filters.enabled(provider) && self.filters.refresh().await.is_err() {
            eprintln!(r#"{{"event":"filter_update_failed"}}"#);
        }
    }

    pub fn open(
        &self,
        mut interrupt: Interrupt,
        provider: &'static str,
        raw: &str,
        session: &Session,
        failed: Arc<AtomicBool>,
    ) -> Result<AudioInput, String> {
        let url = stream_url(raw)?;
        let slot = self.cache.slot(provider, url);
        if !session.attached() && !slot.cached().is_some_and(|clip| clip.complete()) {
            interrupt.wait(self.refresh(provider))?;
        }
        self.allow(provider, slot.url())?;
        self.input(interrupt, slot, session, failed)
    }

    fn input(
        &self,
        interrupt: Interrupt,
        slot: Slot,
        session: &Session,
        failed: Arc<AtomicBool>,
    ) -> Result<AudioInput, String> {
        if let Some(input) = session.input(interrupt.clone(), failed.clone()) {
            return Ok(input);
        }
        let mut reader = self.reader(interrupt.clone(), slot, failed.clone())?;
        if let Some(transfer) = reader.buffer() {
            session.attach(transfer);
            return session
                .input(interrupt, failed)
                .ok_or_else(|| "Запись недоступна".into());
        }
        if let Some(clip) = reader.small_clip().map_err(|_| "Неполная аудиозапись")?
        {
            let len = clip.get_ref().bytes.len() as u64;
            return Ok((Box::new(clip), Some(len)));
        }
        let len = reader.seekable_len();
        Ok((Box::new(reader), len))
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

    pub async fn prefetch(
        &self,
        provider: &'static str,
        raw: &str,
        full_only: bool,
    ) -> Result<(), String> {
        let url = stream_url(raw)?;
        let slot = self.cache.slot(provider, url);
        if !slot.cached().is_some_and(|clip| clip.complete()) {
            self.refresh(provider).await;
        }
        self.allow(provider, slot.url())?;
        self.load(slot, full_only).await
    }

    async fn load(&self, slot: Slot, full_only: bool) -> Result<(), String> {
        if slot.cached().is_some() || slot.staged() {
            return Ok(());
        }
        if let Some(transfer) = slot.loading() {
            return transfer.finished().await;
        }
        let response = self.request(slot.url()).await?;
        let meta = Meta::read(&response)?;
        if let Some(len) = meta.recording_len() {
            let transfer = Transfer::start(
                &tokio::runtime::Handle::current(),
                slot.clone(),
                response,
                meta,
                len,
            );
            slot.share(&transfer);
            return transfer.finished().await;
        }
        if full_only {
            return Ok(());
        }
        tokio::time::timeout(Duration::from_secs(12), self.prefix(slot, response, meta))
            .await
            .map_err(|_| "Истекло время предзагрузки")?
    }

    async fn prefix(
        &self,
        mut slot: Slot,
        mut response: Response,
        meta: Meta,
    ) -> Result<(), String> {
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
