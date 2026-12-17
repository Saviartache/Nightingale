mod api;
mod browse;
mod catalog;
mod links;
#[cfg(feature = "desktop")]
mod oauth;
mod stream;

use super::{
    AudioSource, Call, CatalogItem, CatalogKind, CatalogPage, MusicProvider, ProviderAccount,
    ProviderBadge, ProviderCapabilities, web,
};
use crate::core::Track;
use api::Api;
use reqwest::{Client, Url};

#[cfg(test)]
#[path = "../../../../tests/plugins/providers/yandex/mod.rs"]
mod tests;

pub struct YandexMusicProvider {
    api: Api,
}

impl YandexMusicProvider {
    pub fn new(client: Client) -> Self {
        Self {
            api: Api::new(client),
        }
    }
}

impl MusicProvider for YandexMusicProvider {
    fn id(&self) -> &'static str {
        "yandex"
    }

    fn name(&self) -> &'static str {
        "Яндекс Музыка"
    }

    fn description(&self) -> &'static str {
        if self.api.signed_in() {
            "Плюс · поиск и воспроизведение в Nightingale"
        } else {
            "По подписке · Яндекс Плюс"
        }
    }

    fn icon(&self) -> Option<char> {
        Some('\u{f06c4}') // md-asterisk
    }

    fn service_badge(&self) -> ProviderBadge<'static> {
        ProviderBadge::branded(self, "Яндекс", [255, 190, 0])
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            external_link: true,
            temporary_urls: true,
            search: true,
            artists: true,
            albums: true,
            recommendations: true,
            metadata: true,
            playlists: true,
            playback: true,
            filtering: true,
            ..Default::default()
        }
    }

    fn account(&self) -> Option<&dyn ProviderAccount> {
        Some(&self.api)
    }

    fn track_link(&self, url: &Url) -> Result<Option<Track>, String> {
        Ok(links::track(url))
    }

    fn playlist_link(&self, url: &Url) -> Option<String> {
        links::playlist(url)
    }

    fn catalog_link(&self, url: &Url) -> Option<CatalogItem> {
        browse::from_url(url)
    }

    fn search_catalog(
        &self,
        kind: CatalogKind,
        query: String,
        offset: usize,
        limit: usize,
    ) -> Call<'_, Vec<CatalogItem>> {
        Box::pin(async move { browse::search(&self.api, kind, &query, offset, limit).await })
    }

    fn browse(&self, item: CatalogItem) -> Call<'_, CatalogPage> {
        Box::pin(browse::browse(&self.api, item))
    }

    fn allows_artwork(&self, url: &Url) -> bool {
        links::allows_artwork(url)
    }

    fn open_original(&self, track: Track) -> Call<'_, ()> {
        Box::pin(async move {
            let id = links::track_id(&track)?;
            let url = Url::parse(&format!("https://music.yandex.ru/track/{id}"))
                .map_err(|_| "Неверная ссылка Яндекс Музыки")?;
            web::open(url).await
        })
    }

    fn search(&self, query: String, offset: usize, limit: usize) -> Call<'_, Vec<Track>> {
        Box::pin(async move { catalog::search(&self.api, &query, offset, limit).await })
    }

    fn discover(&self, artist: String, offset: usize, limit: usize) -> Call<'_, Vec<Track>> {
        Box::pin(async move { catalog::discover(&self.api, &artist, offset, limit).await })
    }

    fn recommendations(&self) -> Call<'_, Vec<Track>> {
        Box::pin(catalog::recommendations(&self.api))
    }

    fn metadata(&self, id: String) -> Call<'_, Track> {
        Box::pin(async move { catalog::metadata(&self.api, &id).await })
    }

    fn playlist(&self, id: String) -> Call<'_, Vec<Track>> {
        Box::pin(async move { catalog::playlist(&self.api, &id).await })
    }

    fn sources(&self, track: Track) -> Call<'_, Vec<AudioSource>> {
        Box::pin(async move { stream::sources(&self.api, links::track_id(&track)?).await })
    }

    fn bookmark(&self, track: &Track) -> Track {
        let mut saved = track.clone();
        if let Some(raw) = &saved.artwork
            && raw.contains("://")
            && !Url::parse(raw).is_ok_and(|url| self.allows_artwork(&url))
        {
            saved.artwork = None;
        }
        saved
    }
}
