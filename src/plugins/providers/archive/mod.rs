mod album;
mod links;
mod search;

use super::{AudioSource, Call, MusicProvider, ProviderBadge, ProviderCapabilities, web};
use crate::core::{PlaybackSource, Track};
use album::Album;
use reqwest::{Client, Url};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

#[cfg(test)]
#[path = "../../../../tests/plugins/providers/archive.rs"]
mod tests;

const NAME: &str = "Internet Archive";
const INVALID: &str = "Неверная ссылка на запись Internet Archive";

pub struct ArchiveProvider {
    client: Client,
    albums: Mutex<VecDeque<Arc<Album>>>,
}

impl ArchiveProvider {
    pub fn new(client: Client) -> Self {
        Self {
            client,
            albums: Mutex::default(),
        }
    }
}

fn track_id(track: &Track) -> Result<&str, String> {
    if track.provider != "archive" || track.id.strip_prefix("archive:") != Some(&track.source_id) {
        return Err(INVALID.into());
    }
    Ok(links::split(&track.source_id).ok_or(INVALID)?.0)
}

impl MusicProvider for ArchiveProvider {
    fn id(&self) -> &'static str {
        "archive"
    }

    fn name(&self) -> &'static str {
        NAME
    }

    fn description(&self) -> &'static str {
        "Поиск по музыкальным коллекциям, альбомы и открытые MP3"
    }

    fn icon(&self) -> Option<char> {
        Some('\u{f19c}')
    }

    fn badge<'a>(&'a self, _: &'a Track) -> ProviderBadge<'a> {
        ProviderBadge {
            name: NAME,
            label: "Archive",
            icon: self.icon(),
            accent: Some([82, 115, 150]),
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
        Ok(links::track(url))
    }

    fn playlist_link(&self, url: &Url) -> Option<String> {
        links::album(url).map(str::to_owned)
    }

    fn cover_url(&self, source_id: &str, _: bool) -> Option<String> {
        let (id, _) = links::split(source_id)?;
        Some(format!("https://archive.org/services/img/{id}"))
    }

    fn allows_artwork(&self, url: &Url) -> bool {
        links::trusted_origin(url)
            && url.query().is_none()
            && url.fragment().is_none()
            && url
                .path()
                .strip_prefix("/services/img/")
                .is_some_and(links::identifier)
    }

    fn open_original(&self, track: Track) -> Call<'_, ()> {
        Box::pin(async move {
            track_id(&track)?;
            let url = links::original(&track.source_id).ok_or(INVALID)?;
            web::open(url).await
        })
    }

    fn search(&self, query: String, offset: usize, limit: usize) -> Call<'_, Vec<Track>> {
        Box::pin(async move { self.find(Some(query.trim()), offset, limit).await })
    }

    fn recommendations(&self) -> Call<'_, Vec<Track>> {
        Box::pin(self.find(None, 0, 20))
    }

    fn playlist(&self, id: String) -> Call<'_, Vec<Track>> {
        Box::pin(async move { Ok(self.album(&id).await?.tracks.clone()) })
    }

    fn metadata(&self, id: String) -> Call<'_, Track> {
        Box::pin(async move {
            let source = id.strip_prefix("archive:").unwrap_or(&id);
            let (id, _) = links::split(source).ok_or(INVALID)?;
            self.album(id).await?.find(source).cloned()
        })
    }

    fn sources(&self, track: Track) -> Call<'_, Vec<AudioSource>> {
        Box::pin(async move {
            let album = self.album(track_id(&track)?).await?;
            let url = album.stream(&track.source_id)?;
            Ok(vec![AudioSource {
                playback: PlaybackSource::Direct(self.id(), url.into()),
                format: "mp3".into(),
                quality: track.quality,
                download: None,
            }])
        })
    }
}
