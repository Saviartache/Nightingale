use super::{PlaybackSource, Track};
use std::{collections::BTreeMap, future::Future, pin::Pin, sync::Arc};
use tokio::sync::broadcast;

pub type Call<'a, T> = Pin<Box<dyn Future<Output = Result<T, String>> + Send + 'a>>;

#[derive(Clone, Copy, Default, Debug)]
pub struct ProviderCapabilities {
    pub temporary_urls: bool,
    pub search: bool,
    pub recommendations: bool,
    pub metadata: bool,
    pub library: bool,
    pub favorites: bool,
    pub playlists: bool,
    pub playback: bool,
    pub download: bool,
    pub sync: bool,
    pub events: bool,
    pub filtering: bool,
}

#[derive(Clone, Debug)]
pub enum ProviderEvent {
    LibraryChanged,
}

#[derive(Clone)]
pub struct AudioSource {
    pub playback: PlaybackSource,
    pub format: String,
    pub quality: String,
    pub download: Option<String>,
}

impl std::fmt::Debug for AudioSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AudioSource")
            .field("playback", &self.playback)
            .field("format", &self.format)
            .field("quality", &self.quality)
            .field("downloadable", &self.download.is_some())
            .finish()
    }
}

fn unsupported<T>() -> Call<'static, T> {
    Box::pin(async { Err("Операция недоступна у провайдера".into()) })
}

pub trait MusicProvider: Send + Sync {
    fn id(&self) -> &'static str;
    fn name(&self) -> &'static str;
    fn capabilities(&self) -> ProviderCapabilities;
    fn search(&self, _query: String, _offset: usize, _limit: usize) -> Call<'_, Vec<Track>> {
        unsupported()
    }
    fn recommendations(&self) -> Call<'_, Vec<Track>> {
        unsupported()
    }
    fn metadata(&self, _id: String) -> Call<'_, Track> {
        unsupported()
    }
    fn library(&self, _offset: usize, _limit: usize) -> Call<'_, Vec<Track>> {
        unsupported()
    }
    fn favorites(&self) -> Call<'_, Vec<Track>> {
        unsupported()
    }
    fn favorite(&self, _id: String, _value: bool) -> Call<'_, ()> {
        unsupported()
    }
    fn playlists(&self) -> Call<'_, Vec<(String, String)>> {
        unsupported()
    }
    fn playlist(&self, _id: String) -> Call<'_, Vec<Track>> {
        unsupported()
    }
    fn sources(&self, _track: Track) -> Call<'_, Vec<AudioSource>> {
        unsupported()
    }
    fn play(&self, track: Track) -> Call<'_, PlaybackSource> {
        Box::pin(async move {
            self.sources(track)
                .await?
                .into_iter()
                .next()
                .map(|s| s.playback)
                .ok_or_else(|| "Нет доступных источников".to_owned())
        })
    }
    fn downloads(&self, track: Track) -> Call<'_, Vec<AudioSource>> {
        if !self.capabilities().download {
            return unsupported();
        }
        Box::pin(async move {
            Ok(self
                .sources(track)
                .await?
                .into_iter()
                .filter(|s| s.download.is_some())
                .collect())
        })
    }
    fn sync(&self) -> Call<'_, ()> {
        unsupported()
    }
    fn subscribe(&self) -> Result<broadcast::Receiver<ProviderEvent>, String> {
        Err("Провайдер не отправляет события".into())
    }
    fn bookmark(&self, track: &Track) -> Track {
        track.clone()
    }
}

#[derive(Clone, Default)]
pub struct ProviderRegistry(BTreeMap<&'static str, Arc<dyn MusicProvider>>);

impl ProviderRegistry {
    pub fn register(&mut self, provider: impl MusicProvider + 'static) -> Result<(), String> {
        let id = provider.id();
        if id.is_empty() || self.0.contains_key(id) {
            return Err("Неверный или занятый идентификатор провайдера".into());
        }
        self.0.insert(id, Arc::new(provider));
        Ok(())
    }

    pub fn get(&self, id: &str) -> Result<&dyn MusicProvider, String> {
        self.0
            .get(id)
            .map(Arc::as_ref)
            .ok_or_else(|| format!("Нет провайдера {id}"))
    }

    pub fn iter(&self) -> impl Iterator<Item = &dyn MusicProvider> {
        self.0.values().map(Arc::as_ref)
    }

    pub fn bookmark(&self, track: &Track) -> Track {
        self.get(&track.provider)
            .map_or_else(|_| track.clone(), |p| p.bookmark(track))
    }

    pub async fn resolve(&self, track: Track, online: bool) -> Result<PlaybackSource, String> {
        if !online && let Some(path) = track.local_path {
            return Ok(PlaybackSource::Local(path));
        }
        self.get(&track.provider)?.play(track).await
    }
}
