mod abr;
mod catalog;
mod continuation;
mod guest;
mod music;
mod page;
mod playlist;
mod ranges;
mod sabr;
mod stream;
mod ump;

#[cfg(test)]
#[path = "../../../../tests/plugins/providers/youtube/catalog.rs"]
mod catalog_tests;

use super::{
    AudioSource, Call, CatalogItem, CatalogKind, CatalogPage, MusicProvider, ProviderBadge,
    ProviderCapabilities, registry::parse_url,
};
use crate::core::Track;
use reqwest::{Client, Url};
use std::time::Duration;
use tokio::time::timeout;

const HOSTS: &[&str] = &["music.youtube.com", "www.youtube.com"];
const TIMEOUT: &str = "Истекло время ожидания ответа YouTube";

pub(super) fn audio_error(error: reqwest::Error) -> &'static str {
    if error.is_timeout() {
        "Истекло время ожидания аудио YouTube"
    } else if error.is_connect() {
        "Не удалось подключиться к аудиосерверу YouTube"
    } else if error.is_body() || error.is_decode() {
        "Не удалось прочитать аудиопоток YouTube"
    } else {
        "Не удалось запросить аудио YouTube"
    }
}

fn valid_id(id: &str) -> bool {
    id.len() == 11 && identifier(id)
}

fn track_id(track: &Track) -> Result<&str, String> {
    if track.provider != "youtube"
        || !valid_id(&track.source_id)
        || track.id.strip_prefix("youtube:") != Some(&track.source_id)
    {
        return Err("Неверный источник YouTube Music".into());
    }
    Ok(&track.source_id)
}

fn identifier(id: &str) -> bool {
    id.bytes()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
}

fn bookmark(id: &str) -> Track {
    Track {
        id: format!("youtube:{id}"),
        provider: "youtube".into(),
        source_id: id.into(),
        title: format!("YouTube · {id}"),
        ..Track::default()
    }
}

fn from_url(url: &Url) -> Option<Track> {
    let id = match url.domain()? {
        "youtu.be" => url.path().strip_prefix('/')?.to_owned(),
        "www.youtube.com" | "music.youtube.com" | "youtube.com" if url.path() == "/watch" => {
            let mut ids = url.query_pairs().filter(|(k, _)| k == "v");
            let id = ids.next()?.1.into_owned();
            if ids.next().is_some() {
                return None;
            }
            id
        }
        _ => return None,
    };
    valid_id(&id).then(|| bookmark(&id))
}

pub struct YouTubeMusicProvider {
    client: Client,
    search: catalog::Search,
    music: music::Search,
}

impl YouTubeMusicProvider {
    pub fn new(client: Client) -> Self {
        Self {
            client,
            search: catalog::Search::default(),
            music: music::Search::default(),
        }
    }

    async fn find(&self, query: &str, offset: usize, limit: usize) -> Result<Vec<Track>, String> {
        let query = query.trim();
        if query.is_empty() || limit == 0 || offset >= 200 {
            return Ok(Vec::new());
        }
        if let Some(track) = parse_url(query).as_ref().and_then(from_url) {
            return Ok(if offset == 0 { vec![track] } else { Vec::new() });
        }
        if query.len() > 1024 || query.chars().any(char::is_control) || query.contains("//") {
            return Err("Недопустимый поисковый запрос".into());
        }
        self.search.find(&self.client, query, offset, limit).await
    }
}

impl MusicProvider for YouTubeMusicProvider {
    fn id(&self) -> &'static str {
        "youtube"
    }

    fn name(&self) -> &'static str {
        "YouTube Music"
    }

    fn icon(&self) -> Option<char> {
        Some('\u{f05c3}')
    }

    fn badge<'a>(&'a self, _: &'a Track) -> ProviderBadge<'a> {
        ProviderBadge {
            name: self.name(),
            label: "YouTube",
            icon: self.icon(),
            accent: Some([235, 27, 55]),
        }
    }

    fn track_link(&self, url: &Url) -> Result<Option<Track>, String> {
        Ok(from_url(url))
    }

    fn playlist_link(&self, url: &Url) -> Option<String> {
        playlist::from_url(url)
    }

    fn catalog_link(&self, url: &Url) -> Option<CatalogItem> {
        music::from_url(url)
    }

    fn allows_artwork(&self, url: &Url) -> bool {
        url.domain() == Some("i.ytimg.com") && url.as_str().len() <= 4096
    }

    fn cover_url(&self, source_id: &str, large: bool) -> Option<String> {
        let variant = if large { "maxresdefault" } else { "hqdefault" };
        valid_id(source_id).then(|| format!("https://i.ytimg.com/vi/{source_id}/{variant}.jpg"))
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
            download: true,
            filtering: true,
            temporary_urls: true,
            ..Default::default()
        }
    }

    fn search(&self, query: String, offset: usize, limit: usize) -> Call<'_, Vec<Track>> {
        Box::pin(async move {
            timeout(Duration::from_secs(19), self.find(&query, offset, limit))
                .await
                .map_err(|_| "Истекло время поиска на YouTube")?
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
            let search = self.music.find(&self.client, kind, query, offset, limit);
            timeout(Duration::from_secs(19), search)
                .await
                .map_err(|_| TIMEOUT)?
        })
    }

    fn browse(&self, item: CatalogItem) -> Call<'_, CatalogPage> {
        Box::pin(music::browse(&self.client, item))
    }

    fn recommendations(&self) -> Call<'_, Vec<Track>> {
        Box::pin(catalog::recommendations(&self.client))
    }

    fn playlist(&self, id: String) -> Call<'_, Vec<Track>> {
        Box::pin(playlist::read(&self.client, id))
    }

    fn open_original(&self, track: Track) -> Call<'_, ()> {
        Box::pin(async move {
            let mut url = Url::parse("https://music.youtube.com/watch").expect("static URL");
            url.query_pairs_mut().append_pair("v", track_id(&track)?);
            tokio::task::spawn_blocking(move || open::that_detached(url.as_str()))
                .await
                .map_err(|_| "Сбой запуска браузера")?
                .map_err(|_| "Не удалось открыть системный браузер".into())
        })
    }

    fn metadata(&self, id: String) -> Call<'_, Track> {
        Box::pin(async move {
            let id = id.strip_prefix("youtube:").unwrap_or(&id);
            stream::read(&self.client, id).await
        })
    }

    fn sources(&self, track: Track) -> Call<'_, Vec<AudioSource>> {
        Box::pin(async move { stream::audio(&self.client, track_id(&track)?).await })
    }

    fn bookmark(&self, track: &Track) -> Track {
        let mut saved = track.clone();
        if saved
            .artwork
            .as_ref()
            .is_some_and(|p| p.starts_with("https://"))
        {
            saved.artwork = None;
        }
        saved
    }
}
