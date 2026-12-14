mod catalog;
mod page;
mod playlist;
mod stream;

use super::{AudioSource, Call, MusicProvider, ProviderCapabilities, registry::parse_url};
use crate::core::Track;
use reqwest::{Client, Url};

pub use playlist::playlist_link;

const HOSTS: &[&str] = &["music.youtube.com", "www.youtube.com"];

fn valid_id(id: &str) -> bool {
    id.len() == 11 && identifier(id)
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

pub fn from_link(link: &str) -> Option<Track> {
    from_url(&parse_url(link)?)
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
}

impl YouTubeMusicProvider {
    pub fn new(client: Client) -> Self {
        Self { client }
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

    fn badge(&self) -> Option<&'static str> {
        Some("YouTube")
    }

    fn track_link(&self, url: &Url) -> Result<Option<Track>, String> {
        Ok(from_url(url))
    }

    fn playlist_link(&self, url: &Url) -> Option<String> {
        playlist::from_url(url)
    }

    fn allows_artwork(&self, url: &Url) -> bool {
        url.domain() == Some("i.ytimg.com") && url.as_str().len() <= 4096
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            search: true,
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
            if offset != 0 || limit == 0 {
                return Ok(Vec::new());
            }
            if let Some(track) = from_link(&query) {
                return Ok(vec![track]);
            }
            catalog::search(&self.client, &query, limit).await
        })
    }

    fn recommendations(&self) -> Call<'_, Vec<Track>> {
        Box::pin(catalog::recommendations(&self.client))
    }

    fn playlist(&self, id: String) -> Call<'_, Vec<Track>> {
        Box::pin(playlist::read(&self.client, id))
    }

    fn metadata(&self, id: String) -> Call<'_, Track> {
        Box::pin(async move {
            let id = id.strip_prefix("youtube:").unwrap_or(&id);
            stream::read(&self.client, id).await.map(|page| page.track)
        })
    }

    fn sources(&self, track: Track) -> Call<'_, Vec<AudioSource>> {
        Box::pin(async move {
            if track.provider != self.id() || track.id != format!("youtube:{}", track.source_id) {
                return Err("Неверный источник YouTube Music".into());
            }
            stream::read(&self.client, &track.source_id).await?.audio
        })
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
