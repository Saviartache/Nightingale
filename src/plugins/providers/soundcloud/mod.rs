mod api;
mod feed;
mod hls;
mod links;
mod page;
mod public;
mod sound;
mod stream;

#[cfg(test)]
#[path = "../../../../tests/plugins/providers/soundcloud.rs"]
mod tests;

use super::{AudioSource, Call, MusicProvider, ProviderBadge, ProviderCapabilities, web};
use super::{CatalogItem, CatalogKind, CatalogPage};
use crate::core::Track;
use page::Page;
use reqwest::{Client, Url};

const INVALID: &str = "Некорректная ссылка SoundCloud";
const INCOMPLETE: &str = "SoundCloud вернул неполные данные";
const UNAVAILABLE: &str = "Запись SoundCloud недоступна";
const SEARCH_SIZE: usize = 10;

fn validate_query(query: &str) -> Result<(), String> {
    if query.len() > 1024
        || query.chars().any(char::is_control)
        || query.contains("//")
        || Url::parse(query).is_ok()
    {
        return Err("Недопустимый поисковый запрос SoundCloud".into());
    }
    Ok(())
}

fn track_id(track: &Track) -> Result<&str, String> {
    if track.provider != "soundcloud"
        || track.id.strip_prefix("soundcloud:") != Some(track.source_id.as_str())
        || !links::track(&track.source_id)
    {
        return Err(INVALID.into());
    }
    Ok(&track.source_id)
}

pub struct SoundCloudProvider {
    client: Client,
    api: api::Api,
}

impl SoundCloudProvider {
    pub fn new(client: Client) -> Self {
        Self {
            client,
            api: api::Api::from_env(),
        }
    }

    async fn page(&self, path: &str, query: Option<&str>) -> Result<Page, String> {
        let mut url = Url::parse("https://m.soundcloud.com").expect("static URL");
        url.set_path(path);
        if let Some(query) = query {
            url.query_pairs_mut().append_pair("q", query);
        }
        let html = web::fetch(self.client.get(url), self.name(), 2 * 1024 * 1024).await?;
        Page::parse(&html)
    }
}

impl MusicProvider for SoundCloudProvider {
    fn id(&self) -> &'static str {
        "soundcloud"
    }

    fn name(&self) -> &'static str {
        "SoundCloud"
    }

    fn description(&self) -> &'static str {
        "Треки, тренды и сеты. Звук AAC и MP3."
    }

    fn icon(&self) -> Option<char> {
        Some('\u{f1be}')
    }

    fn service_badge(&self) -> ProviderBadge<'static> {
        ProviderBadge::branded(self, self.name(), [255, 85, 0])
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            external_link: true,
            search: true,
            artists: true,
            albums: true,
            recommendations: true,
            metadata: true,
            playlists: true,
            playback: true,
            filtering: true,
            temporary_urls: true,
            ..Default::default()
        }
    }

    fn track_link(&self, url: &Url) -> Result<Option<Track>, String> {
        Ok(links::path(url)
            .filter(|id| links::track(id))
            .map(|id| links::bookmark(id, format!("SoundCloud · {id}"))))
    }

    fn playlist_link(&self, url: &Url) -> Option<String> {
        links::path(url)
            .filter(|id| links::playlist(id))
            .map(str::to_owned)
    }

    fn allows_artwork(&self, url: &Url) -> bool {
        links::artwork(url)
    }

    fn catalog_link(&self, url: &Url) -> Option<CatalogItem> {
        let path = links::path(url)?;
        let id = path.strip_suffix("/albums").unwrap_or(path);
        links::profile(id).then(|| CatalogItem {
            kind: CatalogKind::Artist,
            id: id.into(),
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
        Box::pin(async move {
            let query = query.trim();
            if query.is_empty() || limit == 0 || offset >= SEARCH_SIZE {
                return Ok(Vec::new());
            }
            validate_query(query)?;
            let section = match kind {
                CatalogKind::Artist => "people",
                CatalogKind::Album => "albums",
            };
            let page = self.page(&format!("search/{section}"), Some(query)).await?;
            page.items(&format!("{section}:{query}"), kind, offset, limit)
        })
    }

    fn browse(&self, item: CatalogItem) -> Call<'_, CatalogPage> {
        Box::pin(async move {
            let id = &item.id;
            match item.kind {
                CatalogKind::Artist if links::profile(id) => {
                    self.page(&format!("{id}/albums"), None).await?.artist(id)
                }
                CatalogKind::Album if links::playlist(id) => self.page(id, None).await?.album(id),
                _ => Err(INVALID.into()),
            }
        })
    }

    fn open_original(&self, track: Track) -> Call<'_, ()> {
        Box::pin(async move {
            let id = track_id(&track)?;
            let mut url = Url::parse("https://soundcloud.com").expect("static URL");
            url.set_path(id);
            web::open(url).await
        })
    }

    fn sources(&self, track: Track) -> Call<'_, Vec<AudioSource>> {
        Box::pin(async move {
            let id = track_id(&track)?;
            let media = self.page(id, None).await?.media(id)?;
            let load = self.audio(&media, id);
            let source = tokio::time::timeout(std::time::Duration::from_secs(30), load)
                .await
                .map_err(|_| "SoundCloud не ответил вовремя. Повторите попытку")??;
            Ok(vec![source])
        })
    }

    fn search(&self, query: String, offset: usize, limit: usize) -> Call<'_, Vec<Track>> {
        Box::pin(async move {
            let query = query.trim();
            if query.is_empty() || limit == 0 || offset >= SEARCH_SIZE {
                return Ok(Vec::new());
            }
            validate_query(query)?;
            self.page("search/sounds", Some(query))
                .await?
                .search(query, offset, limit)
        })
    }

    fn recommendations(&self) -> Call<'_, Vec<Track>> {
        Box::pin(async move {
            self.page("discover/sets/trending-by-genre:all-genres", None)
                .await?
                .trending()
        })
    }

    fn playlist(&self, id: String) -> Call<'_, Vec<Track>> {
        Box::pin(async move {
            if !links::playlist(&id) {
                return Err(INVALID.into());
            }
            self.page(&id, None).await?.playlist(&id)
        })
    }

    fn metadata(&self, id: String) -> Call<'_, Track> {
        Box::pin(async move {
            let id = id.strip_prefix("soundcloud:").unwrap_or(&id);
            if !links::track(id) {
                return Err(INVALID.into());
            }
            self.page(id, None).await?.metadata(id)
        })
    }
}
