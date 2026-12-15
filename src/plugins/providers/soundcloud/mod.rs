mod api;
mod feed;
mod hls;
mod links;
mod page;
mod sound;
mod stream;

#[cfg(test)]
#[path = "../../../../tests/plugins/providers/soundcloud.rs"]
mod tests;

use super::{AudioSource, Call, MusicProvider, ProviderBadge, ProviderCapabilities, web};
use crate::core::Track;
use page::Page;
use reqwest::{Client, Url};

const INVALID: &str = "Некорректная ссылка SoundCloud";
const INCOMPLETE: &str = "SoundCloud вернул неполные данные";
const UNAVAILABLE: &str = "Запись SoundCloud недоступна";
const SEARCH_SIZE: usize = 10;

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
        if self.api.configured() {
            "Поиск, тренды и сеты. Воспроизведение AAC и MP3 в Nightingale."
        } else {
            "В плеере доступны MP3 из RSS авторов. Для остальных записей нужен доступ к API SoundCloud."
        }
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
            Ok(vec![self.audio(&media, id).await?])
        })
    }

    fn search(&self, query: String, offset: usize, limit: usize) -> Call<'_, Vec<Track>> {
        Box::pin(async move {
            let query = query.trim();
            if query.is_empty() || limit == 0 || offset >= SEARCH_SIZE {
                return Ok(Vec::new());
            }
            if query.len() > 1024
                || query.chars().any(char::is_control)
                || query.contains("//")
                || Url::parse(query).is_ok()
            {
                return Err("Недопустимый поисковый запрос SoundCloud".into());
            }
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
