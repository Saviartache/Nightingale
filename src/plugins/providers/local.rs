use super::{AudioSource, Call, MusicProvider, ProviderBadge, ProviderCapabilities, ProviderEvent};
use crate::core::{PlaybackSource, Track};
use crate::database::Database;
use tokio::sync::broadcast;

pub struct LocalLibraryProvider {
    database: Database,
    events: broadcast::Sender<ProviderEvent>,
}

impl LocalLibraryProvider {
    pub fn new(database: Database) -> Self {
        Self {
            database,
            events: broadcast::channel(16).0,
        }
    }
}

impl MusicProvider for LocalLibraryProvider {
    fn id(&self) -> &'static str {
        super::LOCAL_LIBRARY
    }

    fn name(&self) -> &'static str {
        "На устройстве"
    }

    fn icon(&self) -> Option<char> {
        Some('\u{f0223}') // md-file_music
    }

    fn service_badge(&self) -> ProviderBadge<'static> {
        ProviderBadge::branded(self, "Файл", [0, 144, 112])
    }

    fn badge<'a>(&'a self, track: &'a Track) -> ProviderBadge<'a> {
        let badge = self.service_badge();
        ProviderBadge {
            label: format_label(&track.format).unwrap_or(badge.label),
            ..badge
        }
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            search: true,
            recommendations: true,
            metadata: true,
            library: true,
            playlists: true,
            favorites: true,
            playback: true,
            events: true,
            ..Default::default()
        }
    }

    fn search(&self, query: String, offset: usize, limit: usize) -> Call<'_, Vec<Track>> {
        Box::pin(self.database.search(query, offset, limit))
    }

    fn recommendations(&self) -> Call<'_, Vec<Track>> {
        Box::pin(async move {
            let history = self.database.recent().await?;
            let mut tracks = Vec::new();
            if let Some(last) = history.iter().find(|t| !t.artist.is_empty()) {
                tracks = self.database.artist(last.artist.clone()).await?;
                tracks.retain(|t| !history.iter().any(|h| h.id == t.id));
                tracks.truncate(12);
            }
            for track in history.into_iter().chain(self.library(0, 24).await?) {
                if tracks.len() == 24 {
                    break;
                }
                if !tracks.iter().any(|t| t.id == track.id) {
                    tracks.push(track);
                }
            }
            Ok(tracks)
        })
    }

    fn metadata(&self, id: String) -> Call<'_, Track> {
        Box::pin(async move { self.database.get(id).await?.ok_or("Трек не найден".into()) })
    }

    fn library(&self, offset: usize, limit: usize) -> Call<'_, Vec<Track>> {
        self.search(String::new(), offset, limit)
    }

    fn favorites(&self) -> Call<'_, Vec<Track>> {
        Box::pin(self.database.favorites())
    }

    fn favorite(&self, id: String, value: bool) -> Call<'_, ()> {
        Box::pin(async move {
            self.database.favorite(id, value).await?;
            let _ = self.events.send(ProviderEvent::LibraryChanged);
            Ok(())
        })
    }

    fn playlist(&self, id: String) -> Call<'_, Vec<Track>> {
        Box::pin(async move {
            let id = id.parse().map_err(|_| "Неверный номер плейлиста")?;
            self.database.playlist(id).await
        })
    }

    fn sources(&self, track: Track) -> Call<'_, Vec<AudioSource>> {
        Box::pin(async move {
            let path = track.local_path.ok_or("Нет локального файла")?;
            Ok(vec![AudioSource {
                playback: PlaybackSource::Local(path),
                format: track.format,
                quality: track.quality,
                download: None,
            }])
        })
    }

    fn subscribe(&self) -> Result<broadcast::Receiver<ProviderEvent>, String> {
        Ok(self.events.subscribe())
    }
}

pub(super) fn format_label(format: &str) -> Option<&'static str> {
    let format = format.trim();
    ["FLAC", "MP3", "M4A", "WAV", "OGG", "AIFF"]
        .into_iter()
        .find(|label| label.eq_ignore_ascii_case(format))
}
