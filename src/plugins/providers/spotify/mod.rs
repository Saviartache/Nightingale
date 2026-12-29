mod access;
mod api;
mod catalog;
mod check;
mod key;
mod links;
mod oauth;
mod stream;

#[cfg(test)]
#[path = "../../../../tests/plugins/providers/spotify.rs"]
mod tests;

use super::{
    Call, CatalogItem, CatalogKind, CatalogPage, MusicProvider, PlaybackAccess, ProviderAccount,
    ProviderBadge, ProviderCapabilities, Refusal, web,
};
use crate::core::{PlaybackSource, Track};
use api::Api;
use links::Link;
use reqwest::{Client, Url};

const INVALID: &str = "Некорректная ссылка Spotify";

pub struct SpotifyProvider {
    api: Api,
}

impl SpotifyProvider {
    pub fn new(client: Client) -> Self {
        Self {
            api: Api::new(client),
        }
    }
}

fn checked(track: &Track) -> Result<Link<'_>, String> {
    if track.provider != "spotify" || track.id.strip_prefix("spotify:") != Some(&track.source_id) {
        return Err(INVALID.into());
    }
    Link::from_id(&track.id).ok_or_else(|| INVALID.into())
}

impl MusicProvider for SpotifyProvider {
    fn id(&self) -> &'static str {
        "spotify"
    }

    fn name(&self) -> &'static str {
        "Spotify"
    }

    fn description(&self) -> &'static str {
        if self.api.signed_in() {
            "Premium · поиск и воспроизведение в Nightingale"
        } else {
            "По подписке · Spotify Premium"
        }
    }

    fn account(&self) -> Option<&dyn ProviderAccount> {
        Some(&self.api)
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
            search: true,
            artists: true,
            albums: true,
            recommendations: true,
            playlists: true,
            playback: true,
            metadata: true,
            ..Default::default()
        }
    }

    fn track_link(&self, url: &Url) -> Result<Option<Track>, String> {
        Ok(Link::from_url(url).and_then(Link::track))
    }

    fn playlist_link(&self, url: &Url) -> Option<String> {
        let link = Link::from_url(url)?;
        (link.kind == "playlist").then(|| link.id.into())
    }

    fn catalog_link(&self, url: &Url) -> Option<CatalogItem> {
        Link::from_url(url)?.catalog()
    }

    fn collection_link(&self, track: &Track) -> Option<Url> {
        if track.source_id.starts_with("track:") {
            return None;
        }
        let link = checked(track).ok()?;
        matches!(link.kind, "album" | "playlist").then(|| link.original())
    }

    fn search(&self, query: String, offset: usize, limit: usize) -> Call<'_, Vec<Track>> {
        Box::pin(async move { catalog::search(&self.api, &query, offset, limit).await })
    }

    fn discover(&self, artist: String, offset: usize, limit: usize) -> Call<'_, Vec<Track>> {
        Box::pin(async move { catalog::discover(&self.api, &artist, offset, limit).await })
    }

    fn search_catalog(
        &self,
        kind: CatalogKind,
        query: String,
        offset: usize,
        limit: usize,
    ) -> Call<'_, Vec<CatalogItem>> {
        Box::pin(
            async move { catalog::search_catalog(&self.api, kind, &query, offset, limit).await },
        )
    }

    fn browse(&self, item: CatalogItem) -> Call<'_, CatalogPage> {
        Box::pin(catalog::browse(&self.api, item))
    }

    fn playlist(&self, id: String) -> Call<'_, Vec<Track>> {
        Box::pin(async move { catalog::playlist(&self.api, &id).await })
    }

    fn recommendations(&self) -> Call<'_, Vec<Track>> {
        Box::pin(catalog::recommendations(&self.api))
    }

    fn allows_artwork(&self, url: &Url) -> bool {
        artwork(url)
    }

    fn metadata(&self, id: String) -> Call<'_, Track> {
        Box::pin(async move { catalog::metadata(&self.api, &id).await })
    }

    fn open_original(&self, track: Track) -> Call<'_, ()> {
        Box::pin(async move { web::open(checked(&track)?.original()).await })
    }

    fn play(&self, track: Track) -> Call<'_, PlaybackSource> {
        Box::pin(async move {
            if checked(&track)?.kind != "track" {
                return Err("Для воспроизведения выберите трек Spotify".into());
            }
            let user = self.api.user()?;
            stream::source(
                user.session.clone(),
                user.access.clone(),
                &track.id,
                track.duration_ms,
            )
        })
    }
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
