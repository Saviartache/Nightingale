mod catalog;
mod stream;

#[cfg(test)]
#[path = "../../../../tests/plugins/providers/audius.rs"]
mod tests;

use super::{AudioSource, Call, MusicProvider, ProviderBadge, ProviderCapabilities, web};
use crate::core::Track;
use reqwest::{Client, Url};

const API: &str = "https://api.audius.co/v1";
const INVALID: &str = "Неверная ссылка Audius";
const UNAVAILABLE: &str = "Запись Audius недоступна для публичного воспроизведения";

pub struct AudiusProvider {
    client: Client,
}

impl AudiusProvider {
    pub fn new(client: Client) -> Self {
        Self { client }
    }
}

fn slug(part: &str) -> bool {
    !part.is_empty()
        && !matches!(part, "." | "..")
        && part.len() <= 768
        && part
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b'~' | b'%'))
        && part.split('%').skip(1).all(|s| {
            s.get(..2)
                .and_then(|hex| u8::from_str_radix(hex, 16).ok())
                .is_some_and(|byte| byte >= 128)
        })
}

fn valid_path(path: &str, collection: bool) -> bool {
    let Some((user, tail)) = path.strip_prefix('/').and_then(|s| s.split_once('/')) else {
        return false;
    };
    if !slug(user) || user.len() > 64 {
        return false;
    }
    if collection {
        tail.split_once('/')
            .is_some_and(|(kind, name)| matches!(kind, "album" | "playlist") && slug(name))
    } else {
        slug(tail)
    }
}

fn link(url: &Url, collection: bool) -> Option<&str> {
    let path = url.path().strip_suffix('/').unwrap_or(url.path());
    (url.scheme() == "https"
        && url.domain() == Some("audius.co")
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && valid_path(path, collection))
    .then_some(path)
}

fn bookmark(path: &str) -> Track {
    Track {
        id: format!("audius:{path}"),
        provider: "audius".into(),
        source_id: path.into(),
        ..Track::default()
    }
}

fn source(track: &Track) -> Result<&str, String> {
    if track.provider != "audius"
        || track.id.strip_prefix("audius:") != Some(&track.source_id)
        || !valid_path(&track.source_id, false)
    {
        return Err(INVALID.into());
    }
    Ok(&track.source_id)
}

impl MusicProvider for AudiusProvider {
    fn id(&self) -> &'static str {
        "audius"
    }

    fn name(&self) -> &'static str {
        "Audius"
    }

    fn description(&self) -> &'static str {
        "Поиск, популярные треки, альбомы и плейлисты"
    }

    fn icon(&self) -> Option<char> {
        Some('\u{f147d}')
    }

    fn badge<'a>(&'a self, _: &'a Track) -> ProviderBadge<'a> {
        ProviderBadge {
            name: self.name(),
            label: self.name(),
            icon: self.icon(),
            accent: Some([126, 53, 223]),
        }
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
        Ok(link(url, false).map(bookmark))
    }

    fn playlist_link(&self, url: &Url) -> Option<String> {
        link(url, true).map(str::to_owned)
    }

    fn allows_artwork(&self, url: &Url) -> bool {
        catalog::artwork(url)
    }

    fn search(&self, query: String, offset: usize, limit: usize) -> Call<'_, Vec<Track>> {
        Box::pin(catalog::list(&self.client, Some(query), offset, limit))
    }

    fn recommendations(&self) -> Call<'_, Vec<Track>> {
        Box::pin(catalog::list(&self.client, None, 0, 20))
    }

    fn playlist(&self, id: String) -> Call<'_, Vec<Track>> {
        Box::pin(catalog::playlist(&self.client, id))
    }

    fn metadata(&self, id: String) -> Call<'_, Track> {
        Box::pin(async move {
            let path = id.strip_prefix("audius:").unwrap_or(&id);
            let key = stream::resolve(&self.client, path).await?;
            catalog::read(&self.client, path, &key).await
        })
    }

    fn open_original(&self, track: Track) -> Call<'_, ()> {
        Box::pin(async move {
            let url = Url::parse(&format!("https://audius.co{}", source(&track)?))
                .map_err(|_| INVALID)?;
            web::open(url).await
        })
    }

    fn sources(&self, track: Track) -> Call<'_, Vec<AudioSource>> {
        Box::pin(async move { stream::sources(&self.client, source(&track)?).await })
    }
}
