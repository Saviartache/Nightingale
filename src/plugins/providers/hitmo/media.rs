use super::catalog::{Album, Artist};
use super::transport::{INVALID, MISSING, field};
use super::{AudioSource, Site, Track, Url, bookmark, valid_text};
use crate::core::PlaybackSource;
use serde::Deserialize;
use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const CAPACITY: usize = 512;

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Song {
    file_id: u64,
    title: String,
    artist: String,
    duration: u32,
    bitrate: Option<u32>,
    play: Option<String>,
    download: Option<String>,
    image_info: Option<Image>,
    #[serde(default)]
    pub(super) albums_list: Vec<Album>,
    pub(super) artist_collection: Option<Artist>,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Image {
    image_url: Option<String>,
}

#[derive(Default)]
struct Entries {
    order: VecDeque<u64>,
    sources: HashMap<u64, (Instant, AudioSource)>,
}

#[derive(Default)]
pub(super) struct Media(Mutex<Entries>);

impl Media {
    pub(super) fn get(&self, id: u64) -> Option<AudioSource> {
        let entries = self.0.lock().ok()?;
        let (created, source) = entries.sources.get(&id)?;
        (created.elapsed() < Duration::from_secs(300)).then(|| source.clone())
    }

    fn insert(&self, id: u64, source: AudioSource) {
        let mut entries = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if entries
            .sources
            .insert(id, (Instant::now(), source))
            .is_some()
        {
            return;
        }
        entries.order.push_back(id);
        if entries.order.len() > CAPACITY
            && let Some(old) = entries.order.pop_front()
        {
            entries.sources.remove(&old);
        }
    }
}

impl Site {
    pub(super) fn allowed(&self, url: &Url, cdn: &str) -> bool {
        (url.domain() == Some(cdn) || url.domain() == self.base.domain())
            && crate::network::public_url(url.as_str()).is_ok()
    }

    fn audio(&self, value: Option<String>, cdn: &str) -> Option<String> {
        value.filter(|raw| {
            raw.ends_with(".mp3") && Url::parse(raw).is_ok_and(|url| self.allowed(&url, cdn))
        })
    }

    pub(super) fn track(&self, song: Song, album: Option<&str>) -> Result<Track, String> {
        let id = song.file_id;
        if id == 0 || !valid_text(&song.title) || !valid_text(&song.artist) {
            return Err(INVALID.into());
        }
        let mut track = bookmark(id);
        track.title = song.title;
        track.artist = song.artist;
        track.duration_ms = u64::from(song.duration) * 1000;
        if let Some(rate @ 1..=9999) = song.bitrate {
            track.quality = format!("{rate} кбит/с");
        }
        if let Some(title) = album.or_else(|| song.albums_list.first().map(|a| a.title.as_str()))
            && valid_text(title)
        {
            track.album = title.to_owned();
        }
        track.artwork = song
            .image_info
            .and_then(|image| image.image_url)
            .filter(|raw| Url::parse(raw).is_ok_and(|url| self.allowed(&url, "s1.hitmo.net")));
        if let Some(play) = self.audio(song.play, "p1.hitmo.net") {
            self.media.insert(
                id,
                AudioSource {
                    playback: PlaybackSource::Direct("hitmo", play),
                    format: track.format.clone(),
                    quality: track.quality.clone(),
                    download: self.audio(song.download, "d1.hitmo.net"),
                },
            );
        }
        Ok(track)
    }

    pub(super) async fn detail(&self, id: u64) -> Result<Track, String> {
        let url = self.url(&format!("/track/{id}"));
        let data = self.page(url).await?.ok_or(MISSING)?;
        let song: Song = field(&data, r#""item":"#)?;
        if song.file_id != id {
            return Err("Hitmo вернул другой трек".into());
        }
        self.track(song, None)
    }

    pub(super) async fn source(&self, id: u64, track: Track) -> Result<AudioSource, String> {
        let mut source = if let Some(source) = self.media.get(id) {
            source
        } else {
            self.detail(id).await?;
            self.media.get(id).ok_or("На Hitmo нет доступного аудио")?
        };
        // The album listing can omit bitrate. Keep the chosen original variant resumable.
        if track.format == "mp3" && (track.quality.is_empty() || source.quality.is_empty()) {
            source.quality = track.quality;
        }
        Ok(source)
    }
}
