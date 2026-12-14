mod pages;

use super::{account::Session, bookmark, playlist::valid_playlist, valid_id};
use crate::core::Track;
use futures::{StreamExt, TryStreamExt, stream};
use pages::{Pages, Resource};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, Weak};

#[cfg(test)]
use pages::Page;
#[cfg(test)]
#[path = "../../../../../tests/plugins/providers/youtube_data.rs"]
mod tests;

fn text(value: &Value) -> Option<&str> {
    let text = value.as_str()?.trim();
    (!text.is_empty() && text.len() <= 4096 && !text.chars().any(char::is_control)).then_some(text)
}

fn duration(label: &str) -> Option<u64> {
    let (date, mut clock) = label.strip_prefix('P')?.split_once('T')?;
    let days = if date.is_empty() {
        0
    } else {
        date.strip_suffix('D')?.parse::<u64>().ok()?
    };
    if clock.is_empty() {
        return None;
    }
    let mut seconds = days.checked_mul(86400)?;
    for (suffix, scale) in [('H', 3600), ('M', 60), ('S', 1)] {
        if let Some((number, rest)) = clock.split_once(suffix) {
            let value = number.parse::<u64>().ok()?;
            seconds = seconds.checked_add(value.checked_mul(scale)?)?;
            clock = rest;
        }
    }
    clock.is_empty().then_some(seconds)?.checked_mul(1000)
}

fn track(item: &Value) -> Option<Track> {
    let id = item["id"].as_str().filter(|id| valid_id(id))?;
    let snippet = &item["snippet"];
    if matches!(
        snippet["liveBroadcastContent"].as_str(),
        Some("live" | "upcoming")
    ) {
        return None;
    }
    let mut track = bookmark(id);
    track.title = text(&snippet["title"])?.into();
    track.artist = text(&snippet["channelTitle"])?.into();
    track.duration_ms = item["contentDetails"]["duration"]
        .as_str()
        .and_then(duration)
        .unwrap_or_default();
    Some(track)
}

fn ordered(ids: &[&str], rows: &[Value]) -> Vec<Track> {
    let by_id: HashMap<_, _> = rows
        .iter()
        .filter_map(|row| Some((row["id"].as_str()?, row)))
        .collect();
    ids.iter().filter_map(|id| track(by_id.get(id)?)).collect()
}

async fn videos(session: &Session, ids: &[&str]) -> Result<Vec<Track>, String> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let mut pages = Pages::new(Resource::Videos, &[("id", &ids.join(","))]);
    let rows = pages.next(session).await?.unwrap_or_default();
    Ok(ordered(ids, &rows))
}

pub(super) async fn metadata(session: &Session, id: &str) -> Result<Track, String> {
    if !valid_id(id) {
        return Err("Неверный ID видео".into());
    }
    videos(session, &[id])
        .await?
        .pop()
        .ok_or_else(|| "Запись YouTube недоступна".into())
}

fn playlist_name(item: &Value) -> Option<(String, String)> {
    let id = item["id"].as_str().filter(|id| valid_playlist(id))?;
    Some((id.into(), text(&item["snippet"]["title"])?.into()))
}

pub(super) async fn playlists(session: &Session) -> Result<Vec<(String, String)>, String> {
    let mut pages = Pages::new(Resource::Playlists, &[("mine", "true")]);
    let mut result = Vec::new();
    while let Some(items) = pages.next(session).await? {
        result.extend(items.iter().filter_map(playlist_name));
    }
    Ok(result)
}

pub(super) async fn playlist(session: &Session, id: &str) -> Result<Vec<Track>, String> {
    let mut pages = Pages::new(Resource::PlaylistItems, &[("playlistId", id)]);
    let mut ids = Vec::new();
    while let Some(items) = pages.next(session).await? {
        ids.extend(items.iter().filter_map(|item| {
            item["contentDetails"]["videoId"]
                .as_str()
                .filter(|id| valid_id(id))
                .map(str::to_owned)
        }));
    }
    let chunks = stream::iter(ids)
        .chunks(50)
        .map(|group| async move {
            let ids = group.iter().map(String::as_str).collect::<Vec<_>>();
            videos(session, &ids).await
        })
        .buffered(4)
        .try_collect::<Vec<_>>()
        .await?;
    Ok(chunks.into_iter().flatten().collect())
}

pub(super) async fn favorites(session: &Session) -> Result<Vec<Track>, String> {
    let mut pages = Pages::new(Resource::Videos, &[("myRating", "like")]);
    let mut result = Vec::new();
    while let Some(items) = pages.next(session).await? {
        result.extend(items.iter().filter_map(track));
    }
    Ok(result)
}

pub(super) async fn charts(session: &Session) -> Result<Vec<Track>, String> {
    let mut pages = Pages::new(
        Resource::Videos,
        &[("chart", "mostPopular"), ("videoCategoryId", "10")],
    );
    let items = pages.next(session).await?.unwrap_or_default();
    Ok(items.iter().filter_map(track).collect())
}

pub(super) struct Search {
    owner: Weak<Session>,
    query: String,
    pages: Pages,
    tracks: Vec<Track>,
    requests: u8,
}

impl Search {
    pub fn new(session: &Arc<Session>, query: &str) -> Self {
        Self {
            owner: Arc::downgrade(session),
            query: query.into(),
            pages: Pages::new(
                Resource::Search,
                &[("type", "video"), ("videoCategoryId", "10"), ("q", query)],
            ),
            tracks: Vec::new(),
            requests: 0,
        }
    }

    pub fn matches(&self, session: &Arc<Session>, query: &str) -> bool {
        self.query == query && self.owner.ptr_eq(&Arc::downgrade(session))
    }

    pub async fn read(
        &mut self,
        session: &Session,
        offset: usize,
        limit: usize,
    ) -> Result<Vec<Track>, String> {
        while self.tracks.len() < offset.saturating_add(limit) && self.requests < 4 {
            // Cancelled metadata requests must not advance the cached search cursor.
            let mut cursor = self.pages.clone();
            let Some(items) = cursor.next(session).await? else {
                break;
            };
            let ids = items
                .iter()
                .filter_map(|item| item["id"]["videoId"].as_str().filter(|id| valid_id(id)))
                .collect::<Vec<_>>();
            self.tracks.extend(videos(session, &ids).await?);
            self.pages = cursor;
            self.requests += 1;
        }
        session.check()?;
        Ok(self
            .tracks
            .iter()
            .skip(offset)
            .take(limit)
            .cloned()
            .collect())
    }
}
