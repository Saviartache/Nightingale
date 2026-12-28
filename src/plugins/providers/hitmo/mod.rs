mod catalog;
mod media;
mod pages;
mod transport;

#[cfg(test)]
#[path = "../../../../tests/plugins/providers/hitmo/mod.rs"]
mod tests;

use super::{
    AudioSource, Call, CatalogItem, CatalogKind, CatalogPage, MusicProvider, ProviderBadge,
    ProviderCapabilities, validate_base_url,
};
use crate::core::Track;
use reqwest::{Client, Url};
use std::sync::{Arc, RwLock};

const BASE: &str = "https://music.hitmo.net";
const INVALID_ID: &str = "Неверный идентификатор Hitmo";

pub struct HitmoProvider(RwLock<Arc<Site>>);

struct Site {
    base: Url,
    client: Client,
    media: media::Media,
    songs: pages::Search<media::Song>,
    items: pages::Search<catalog::Album>,
}

impl Site {
    fn new(base: Url, client: Client) -> Self {
        Self {
            base,
            client,
            media: Default::default(),
            songs: Default::default(),
            items: Default::default(),
        }
    }

    fn url(&self, path: &str) -> Url {
        let mut url = self.base.clone();
        url.set_path(path);
        url
    }
}

impl HitmoProvider {
    pub fn new(client: Client) -> Self {
        let base = Url::parse(BASE).expect("static URL");
        Self(RwLock::new(Arc::new(Site::new(base, client))))
    }

    fn site(&self) -> Arc<Site> {
        self.0.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn link<'a>(&self, url: &'a Url) -> Option<(&'a str, u64)> {
        if url.scheme() != "https"
            || url.port().is_some()
            || !url.username().is_empty()
            || url.password().is_some()
            || (url.domain() != Some("music.hitmo.net")
                && url.domain() != self.site().base.domain())
        {
            return None;
        }
        let path = url.path().strip_prefix('/')?.trim_end_matches('/');
        let (kind, raw) = path.split_once('/')?;
        let raw = if kind == "artists" {
            raw.strip_suffix("/albums")
                .or_else(|| raw.strip_suffix("/tracks"))
                .unwrap_or(raw)
        } else {
            raw
        };
        Some((kind, identifier(raw).ok()?))
    }
}

fn valid_text(value: &str) -> bool {
    !value.trim().is_empty() && value.len() <= 4096 && !value.chars().any(char::is_control)
}

fn identifier(text: &str) -> Result<u64, String> {
    text.parse::<u64>()
        .ok()
        .filter(|&id| id > 0 && !text.starts_with(['+', '0']))
        .ok_or_else(|| INVALID_ID.into())
}

fn track_id(track: &Track) -> Result<u64, String> {
    if track.provider != "hitmo" || track.id.strip_prefix("hitmo:") != Some(&track.source_id) {
        return Err(INVALID_ID.into());
    }
    identifier(&track.source_id)
}

fn bookmark(id: u64) -> Track {
    Track {
        id: format!("hitmo:{id}"),
        provider: "hitmo".into(),
        source_id: id.to_string(),
        title: format!("Hitmo · {id}"),
        format: "mp3".into(),
        ..Default::default()
    }
}

impl MusicProvider for HitmoProvider {
    fn id(&self) -> &'static str {
        "hitmo"
    }

    fn name(&self) -> &'static str {
        "Hitmo"
    }

    fn icon(&self) -> Option<char> {
        Some('\u{f025}') // fa-headphones
    }

    fn service_badge(&self) -> ProviderBadge<'static> {
        ProviderBadge::branded(self, self.name(), [98, 124, 154])
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            external_link: true,
            search: true,
            artists: true,
            albums: true,
            recommendations: true,
            metadata: true,
            playback: true,
            download: true,
            filtering: true,
            temporary_urls: true,
            ..Default::default()
        }
    }

    fn default_base_url(&self) -> Option<&'static str> {
        Some(BASE)
    }

    fn base_url(&self) -> Option<Url> {
        Some(self.site().base.clone())
    }

    fn set_base_url(&self, url: Url) -> Result<(), String> {
        let url = validate_base_url(url.as_str())?;
        let mut site = self.0.write().map_err(|_| "Ошибка настроек Hitmo")?;
        if site.base != url {
            *site = Arc::new(Site::new(url, site.client.clone()));
        }
        Ok(())
    }

    fn track_link(&self, url: &Url) -> Result<Option<Track>, String> {
        Ok(match self.link(url) {
            Some(("track", id)) => Some(bookmark(id)),
            _ => None,
        })
    }

    fn catalog_link(&self, url: &Url) -> Option<CatalogItem> {
        let (path, id) = self.link(url)?;
        let kind = match path {
            "artists" => CatalogKind::Artist,
            "album" => CatalogKind::Album,
            _ => return None,
        };
        Some(CatalogItem {
            kind,
            id: id.to_string(),
            title: String::new(),
            subtitle: String::new(),
            year: None,
        })
    }

    fn search_catalog(
        &self,
        kind: CatalogKind,
        query: String,
        offset: usize,
        limit: usize,
    ) -> Call<'_, Vec<CatalogItem>> {
        Box::pin(async move { self.site().search_items(kind, &query, offset, limit).await })
    }

    fn browse(&self, item: CatalogItem) -> Call<'_, CatalogPage> {
        Box::pin(async move {
            let id = identifier(&item.id)?;
            let site = self.site();
            match item.kind {
                CatalogKind::Artist => site.artist(id, item.title).await,
                CatalogKind::Album => {
                    let url = site.url(&format!("/album/{id}"));
                    let data = site.page(url).await?.ok_or(transport::MISSING)?;
                    let selected = (valid_text(&item.title)
                        && (item.subtitle.is_empty() || valid_text(&item.subtitle)))
                    .then_some(item);
                    site.album_data(id, &data, selected).await
                }
            }
        })
    }

    fn search(&self, query: String, offset: usize, limit: usize) -> Call<'_, Vec<Track>> {
        Box::pin(async move { self.site().search_tracks(&query, offset, limit).await })
    }

    fn discover(&self, artist: String, offset: usize, limit: usize) -> Call<'_, Vec<Track>> {
        Box::pin(async move { self.site().discover(&artist, offset, limit).await })
    }

    fn recommendations(&self) -> Call<'_, Vec<Track>> {
        Box::pin(async move { self.site().top().await })
    }

    fn metadata(&self, id: String) -> Call<'_, Track> {
        Box::pin(async move {
            let id = identifier(id.strip_prefix("hitmo:").unwrap_or(&id))?;
            self.site().detail(id).await
        })
    }

    fn allows_artwork(&self, url: &Url) -> bool {
        self.site().allowed(url, "s1.hitmo.net")
    }

    fn sources(&self, track: Track) -> Call<'_, Vec<AudioSource>> {
        Box::pin(async move {
            let id = track_id(&track)?;
            Ok(vec![self.site().source(id, track).await?])
        })
    }

    fn open_original(&self, track: Track) -> Call<'_, ()> {
        Box::pin(async move {
            let url = self.site().url(&format!("/track/{}", track_id(&track)?));
            tokio::task::spawn_blocking(move || open::that_detached(url.as_str()))
                .await
                .map_err(|_| "Сбой запуска браузера")?
                .map_err(|_| "Не удалось открыть системный браузер".into())
        })
    }

    fn bookmark(&self, track: &Track) -> Track {
        let mut saved = track.clone();
        if let Some(raw) = &saved.artwork
            && !raw.starts_with("artwork/")
            && !crate::network::public_url(raw)
                .is_ok_and(|url| url.domain() == Some("s1.hitmo.net"))
        {
            saved.artwork = None;
        }
        saved
    }
}
