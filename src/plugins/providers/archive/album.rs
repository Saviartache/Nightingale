use super::{ArchiveProvider, NAME, links, web};
use crate::core::Track;
use reqwest::Url;
use serde_json::Value;
use std::sync::Arc;
use std::time::{Duration, Instant};

const INVALID: &str = "Некорректные данные записи Internet Archive";
const UNAVAILABLE: &str = "В Internet Archive нет доступных MP3 для этой записи";

pub(super) struct Album {
    id: String,
    received: Instant,
    base: Url,
    pub(super) tracks: Vec<Track>,
}

impl ArchiveProvider {
    pub(super) async fn album(&self, id: &str) -> Result<Arc<Album>, String> {
        if !links::identifier(id) {
            return Err(INVALID.into());
        }
        if let Some(album) = self
            .albums
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .find(|a| a.id == id && a.received.elapsed() < Duration::from_secs(180))
        {
            return Ok(Arc::clone(album));
        }
        let url = format!("https://archive.org/metadata/{id}");
        let text = web::fetch(self.client.get(url), NAME, 2 * 1024 * 1024).await?;
        let id = id.to_owned();
        let album = tokio::task::spawn_blocking(move || {
            let data = serde_json::from_str(&text).map_err(|_| INVALID)?;
            Album::parse(&id, &data).map(Arc::new)
        })
        .await
        .map_err(|_| INVALID)??;
        self.remember(Arc::clone(&album));
        Ok(album)
    }

    pub(super) fn remember(&self, album: Arc<Album>) {
        if album.tracks.len() <= 100 {
            let mut albums = self.albums.lock().unwrap_or_else(|e| e.into_inner());
            albums.retain(|a| a.id != album.id);
            albums.truncate(5);
            albums.push_front(album);
        }
    }
}

impl Album {
    pub(super) fn parse(id: &str, data: &Value) -> Result<Self, String> {
        let meta = &data["metadata"];
        if meta["identifier"] != id
            || !matches!(meta["mediatype"].as_str(), Some("audio" | "etree"))
            || restricted(&data["is_dark"])
            || restricted(&meta["access-restricted-item"])
        {
            return Err(UNAVAILABLE.into());
        }
        let base = links::media_base(
            data["server"].as_str().ok_or(INVALID)?,
            data["dir"].as_str().ok_or(INVALID)?,
            id,
        )
        .ok_or(INVALID)?;
        let mut files: Vec<_> = data["files"]
            .as_array()
            .ok_or(INVALID)?
            .iter()
            .filter_map(|file| song(id, meta, file))
            .take(501)
            .collect();
        if files.is_empty() {
            return Err(UNAVAILABLE.into());
        }
        if files.len() > 500 {
            return Err("В записи Internet Archive более 500 треков".into());
        }
        files.sort_by_key(|(index, _)| *index);
        Ok(Self {
            id: id.into(),
            received: Instant::now(),
            base,
            tracks: files.into_iter().map(|(_, track)| track).collect(),
        })
    }

    pub(super) fn find(&self, source: &str) -> Result<&Track, String> {
        self.tracks
            .iter()
            .find(|track| track.source_id == source)
            .ok_or_else(|| UNAVAILABLE.to_owned())
    }

    pub(super) fn stream(&self, source: &str) -> Result<Url, String> {
        let track = self.find(source)?;
        let (_, name) = links::split(&track.source_id).ok_or(INVALID)?;
        let mut url = self.base.clone();
        url.path_segments_mut()
            .map_err(|_| INVALID)?
            .extend(name.split('/'));
        Ok(url)
    }
}

fn restricted(value: &Value) -> bool {
    !value.is_null() && value != false && value != "false" && value != "0" && value != 0
}

fn text(value: &Value) -> Option<&str> {
    let s = value.as_str().or_else(|| value[0].as_str())?.trim();
    (!s.is_empty() && s.len() <= 1024 && !s.chars().any(char::is_control)).then_some(s)
}

fn song(id: &str, meta: &Value, file: &Value) -> Option<(u32, Track)> {
    if restricted(&file["private"])
        || !text(&file["format"])?.contains("MP3")
        || file["size"] == "0"
        || file["size"] == 0
    {
        return None;
    }
    let mut track = links::entry(id, file["name"].as_str()?)?;
    if let Some(title) = text(&file["title"]) {
        track.title = title.into();
    }
    track.artist = text(&file["artist"])
        .or_else(|| text(&file["creator"]))
        .or_else(|| text(&meta["creator"]))
        .unwrap_or_default()
        .into();
    track.album = text(&file["album"])
        .or_else(|| text(&meta["title"]))
        .unwrap_or_default()
        .into();
    track.duration_ms = text(&file["length"]).and_then(duration).unwrap_or(0);
    if let Some(rate @ 1..=640) = text(&file["bitrate"]).and_then(|b| b.parse::<u32>().ok()) {
        track.quality = format!("{rate} кбит/с");
    }
    let index = text(&file["track"])
        .and_then(|s| s.split('/').next()?.parse().ok())
        .unwrap_or(u32::MAX);
    Some((index, track))
}

fn duration(raw: &str) -> Option<u64> {
    let mut parts = raw.rsplit(':');
    let seconds = parts.next()?.parse::<f64>().ok()?;
    let minutes = parts.next().unwrap_or("0").parse::<u32>().ok()?;
    let hours = parts.next().unwrap_or("0").parse::<u32>().ok()?;
    let total = hours as f64 * 3600.0 + minutes as f64 * 60.0 + seconds;
    (parts.next().is_none() && seconds >= 0.0 && total <= 604_800.0)
        .then(|| (total * 1000.0).round() as u64)
}
