mod artists;
mod audio;
mod catalog;
mod links;
mod search;

#[cfg(test)]
#[path = "../../../../tests/plugins/providers/zaycev/mod.rs"]
mod tests;

use super::{
    AudioSource, Call, CatalogItem, CatalogKind, CatalogPage, MusicProvider, ProviderBadge,
    ProviderCapabilities, validate_base_url, web,
};
use crate::core::Track;
use audio::Purpose;
use catalog::tracks;
use reqwest::{Client, Url};
use std::sync::{Arc, RwLock};

const SERVICE: &str = "Zaycev.net";
const BASE: &str = "https://zaycev.net";
const INVALID: &str = "Zaycev.net вернул некорректные данные";
const BAD_ID: &str = "Неверный идентификатор Zaycev.net";

pub struct ZaycevProvider(RwLock<Arc<Site>>);

struct Site {
    client: Client,
    base: Url,
    search: search::Cache,
}

impl Site {
    fn new(client: Client, base: Url) -> Self {
        Self {
            client,
            base,
            search: Default::default(),
        }
    }

    fn url(&self, path: &str) -> Url {
        let mut url = self.base.clone();
        url.set_path(path);
        url
    }
}

impl ZaycevProvider {
    pub fn new(client: Client) -> Self {
        let base = Url::parse(BASE).expect("static URL");
        Self(RwLock::new(Arc::new(Site::new(client, base))))
    }

    // Keep an entire operation on one origin, including pagination and audio resolution.
    fn site(&self) -> Arc<Site> {
        self.0.read().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

impl MusicProvider for ZaycevProvider {
    fn id(&self) -> &'static str {
        "zaycev"
    }

    fn name(&self) -> &'static str {
        SERVICE
    }

    fn description(&self) -> &'static str {
        "Поиск треков и исполнителей, сборники и рекомендации"
    }

    fn icon(&self) -> Option<char> {
        Some('\u{f0907}')
    }

    fn badge<'a>(&'a self, _: &'a Track) -> ProviderBadge<'a> {
        ProviderBadge {
            name: SERVICE,
            label: SERVICE,
            icon: self.icon(),
            accent: Some([62, 139, 218]),
        }
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            external_link: true,
            search: true,
            artists: true,
            recommendations: true,
            playlists: true,
            metadata: true,
            playback: true,
            download: true,
            temporary_urls: true,
            filtering: true,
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
        let base = validate_base_url(url.as_str())?;
        let mut current = self
            .0
            .write()
            .map_err(|_| "Ошибка смены адреса Zaycev.net")?;
        if current.base != base {
            *current = Arc::new(Site::new(current.client.clone(), base));
        }
        Ok(())
    }

    fn track_link(&self, url: &Url) -> Result<Option<Track>, String> {
        Ok(self.site().track_link(url))
    }

    fn playlist_link(&self, url: &Url) -> Option<String> {
        let id = self.site().link(url, "/musicset/")?;
        links::musicset(id).map(|_| id.to_owned())
    }

    fn catalog_link(&self, url: &Url) -> Option<CatalogItem> {
        let id = links::number(self.site().link(url, "/artist/")?)?;
        Some(CatalogItem {
            kind: CatalogKind::Artist,
            id: id.to_string(),
            title: String::new(),
            subtitle: String::new(),
        })
    }

    fn allows_artwork(&self, url: &Url) -> bool {
        self.site().artwork(url.as_str())
    }

    fn open_original(&self, track: Track) -> Call<'_, ()> {
        Box::pin(async move { web::open(self.site().original(links::track_id(&track)?)).await })
    }

    fn search(&self, query: String, offset: usize, limit: usize) -> Call<'_, Vec<Track>> {
        Box::pin(async move { self.site().search(query.trim(), offset, limit).await })
    }

    fn search_catalog(
        &self,
        kind: CatalogKind,
        query: String,
        offset: usize,
        limit: usize,
    ) -> Call<'_, Vec<CatalogItem>> {
        Box::pin(async move {
            let query = query.trim();
            if kind != CatalogKind::Artist || !search::valid(query, offset, limit)? {
                return Ok(Vec::new());
            }
            self.site().artists(query, offset, limit).await
        })
    }

    fn browse(&self, item: CatalogItem) -> Call<'_, CatalogPage> {
        Box::pin(async move {
            if item.kind != CatalogKind::Artist {
                return Err("Альбомы Zaycev.net недоступны".into());
            }
            self.site()
                .artist(links::number(&item.id).ok_or(BAD_ID)?)
                .await
        })
    }

    fn recommendations(&self) -> Call<'_, Vec<Track>> {
        Box::pin(async move {
            let site = self.site();
            let page = site.state(site.url("/recommends/index.html")).await?;
            tracks(&site, &page, "recommends")
        })
    }

    fn playlist(&self, id: String) -> Call<'_, Vec<Track>> {
        Box::pin(async move { self.site().playlist(&id).await })
    }

    fn metadata(&self, id: String) -> Call<'_, Track> {
        Box::pin(async move {
            let id = links::number(id.strip_prefix("zaycev:").unwrap_or(&id)).ok_or(BAD_ID)?;
            self.site().metadata(id).await
        })
    }

    fn sources(&self, track: Track) -> Call<'_, Vec<AudioSource>> {
        Box::pin(async move { self.site().audio(track, Purpose::Play).await })
    }

    fn downloads(&self, track: Track) -> Call<'_, Vec<AudioSource>> {
        Box::pin(async move { self.site().audio(track, Purpose::Download).await })
    }

    fn bookmark(&self, track: &Track) -> Track {
        let mut saved = track.clone();
        if saved
            .artwork
            .as_ref()
            .is_some_and(|s| s.starts_with("https://"))
        {
            saved.artwork = None;
        }
        saved
    }
}
