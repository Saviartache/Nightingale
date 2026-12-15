mod links;

#[cfg(test)]
#[path = "../../../../tests/plugins/providers/spotify.rs"]
mod tests;

use super::{Call, MusicProvider, ProviderBadge, ProviderCapabilities, registry::parse_url, web};
use crate::core::Track;
use links::Link;
use reqwest::{Client, Url};
use serde::Deserialize;

const INVALID: &str = "Некорректная ссылка Spotify";

pub struct SpotifyProvider {
    client: Client,
}

impl SpotifyProvider {
    pub fn new(client: Client) -> Self {
        Self { client }
    }
}

impl MusicProvider for SpotifyProvider {
    fn id(&self) -> &'static str {
        "spotify"
    }

    fn name(&self) -> &'static str {
        "Spotify"
    }

    fn description(&self) -> &'static str {
        "Ссылки на треки, альбомы и плейлисты. Поиск и прослушивание в Spotify."
    }

    fn icon(&self) -> Option<char> {
        Some('\u{f1bc}')
    }

    fn service_badge(&self) -> ProviderBadge<'static> {
        ProviderBadge::branded(self, self.name(), [30, 215, 96])
    }

    fn badge<'a>(&'a self, track: &'a Track) -> ProviderBadge<'a> {
        let (name, label) = match track.source_id.split_once(':') {
            Some(("track", _)) => ("Spotify · Трек", "Spotify трек"),
            Some(("album", _)) => ("Spotify · Альбом", "Spotify альбом"),
            Some(("playlist", _)) => ("Spotify · Плейлист", "Spotify список"),
            _ => return self.service_badge(),
        };
        ProviderBadge {
            name,
            label,
            ..self.service_badge()
        }
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            external_link: true,
            external_search: true,
            metadata: true,
            ..Default::default()
        }
    }

    fn track_link(&self, url: &Url) -> Result<Option<Track>, String> {
        Ok(Link::from_url(url).map(|link| link.track(None)))
    }

    fn allows_artwork(&self, url: &Url) -> bool {
        artwork(url)
    }

    fn metadata(&self, id: String) -> Call<'_, Track> {
        Box::pin(async move {
            let link = Link::from_id(&id).ok_or(INVALID)?;
            let response =
                web::fetch(self.client.get(link.oembed()), self.name(), 64 * 1024).await?;
            preview(link, &response)
        })
    }

    fn open_original(&self, track: Track) -> Call<'_, ()> {
        Box::pin(async move {
            if track.provider != self.id()
                || track.id.strip_prefix("spotify:") != Some(track.source_id.as_str())
            {
                return Err(INVALID.into());
            }
            let link = Link::from_id(&track.id).ok_or(INVALID)?;
            web::open(link.original()).await
        })
    }

    fn open_search(&self, query: String) -> Call<'_, ()> {
        Box::pin(async move { web::open(links::search_url(&query)?).await })
    }
}

#[derive(Deserialize)]
struct OEmbed {
    provider_name: String,
    title: String,
    thumbnail_url: Option<String>,
    iframe_url: Option<String>,
}

fn preview(link: Link<'_>, response: &str) -> Result<Track, String> {
    const ERROR: &str = "Не удалось получить сведения о ссылке Spotify";
    let data: OEmbed = serde_json::from_str(response).map_err(|_| ERROR)?;
    let title = data.title.trim();
    if data.provider_name != "Spotify"
        || title.is_empty()
        || title.len() > 1024
        || title.chars().any(char::is_control)
        || data
            .iframe_url
            .as_deref()
            .is_some_and(|raw| parse_url(raw).as_ref().and_then(Link::from_url) != Some(link))
    {
        return Err(ERROR.into());
    }
    let mut track = link.track(Some(title.into()));
    track.artwork = data
        .thumbnail_url
        .filter(|raw| parse_url(raw).as_ref().is_some_and(artwork));
    Ok(track)
}

fn artwork(url: &Url) -> bool {
    matches!(
        url.domain(),
        Some("i.scdn.co" | "image-cdn-ak.spotifycdn.com" | "image-cdn-fa.spotifycdn.com")
    ) && url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none()
        && url
            .path()
            .strip_prefix("/image/")
            .is_some_and(|hash| hash.len() == 40 && hash.bytes().all(|b| b.is_ascii_hexdigit()))
}
