use reqwest::{Client, Url};
use serde_json::Value;

use super::{HOSTS, catalog, continuation, identifier, page};
use crate::core::Track;

#[cfg(test)]
#[path = "../../../../tests/plugins/providers/playlist.rs"]
mod tests;

const LIMIT: usize = 500;
const LARGE: &str = "В плейлисте больше 500 записей. Выберите более короткий список.";
const INVALID: &str = "YouTube вернул неполный или некорректный плейлист";

fn valid_playlist(id: &str) -> bool {
    (1..=128).contains(&id.len()) && identifier(id)
}

pub(super) fn from_url(url: &Url) -> Option<String> {
    if !HOSTS.contains(&url.domain()?) || url.path() != "/playlist" {
        return None;
    }
    let mut ids = url.query_pairs().filter(|(k, _)| k == "list");
    let id = ids.next()?.1;
    (ids.next().is_none() && valid_playlist(&id)).then(|| id.into_owned())
}

pub(super) async fn read(client: &Client, id: String) -> Result<Vec<Track>, String> {
    if !valid_playlist(&id) {
        return Err("Неверный идентификатор плейлиста".into());
    }
    let mut url = Url::parse("https://www.youtube.com/playlist").expect("static URL");
    url.query_pairs_mut().append_pair("list", &id);
    let mut list = page::initial(client, url, move |data| Playlist::first(data, &id)).await?;
    while let Some(cursor) = list.next.take() {
        let rows = list.pages.next(client, cursor).await?;
        list.append(&rows)?;
    }
    list.finish()
}

struct Playlist {
    pages: continuation::Pages,
    tracks: Vec<Track>,
    next: Option<String>,
    count: usize,
    expected: Option<usize>,
}

impl Playlist {
    fn first(data: &Value, id: &str) -> Result<Self, String> {
        let list = entries(data, id)?;
        let mut pages = continuation::Pages::new(data, "browse");
        if let Some(target) = list["targetId"].as_str() {
            pages = pages.for_target(target);
        }
        let expected = list
            .get("totalVideos")
            .map(|n| {
                n.as_u64()
                    .or_else(|| n.as_str()?.parse().ok())
                    .and_then(|n| usize::try_from(n).ok())
                    .ok_or(INVALID)
            })
            .transpose()?;
        if expected.is_some_and(|n| n > LIMIT) {
            return Err(LARGE.into());
        }
        if list
            .get("continuations")
            .is_some_and(|v| v.as_array().is_none_or(|a| !a.is_empty()))
        {
            return Err(INVALID.into());
        }
        let mut result = Self {
            pages,
            tracks: Vec::new(),
            next: None,
            count: 0,
            expected,
        };
        result.append(list["contents"].as_array().ok_or(INVALID)?)?;
        Ok(result)
    }

    fn append(&mut self, rows: &[Value]) -> Result<(), String> {
        if rows.is_empty() || self.next.is_some() {
            return Err(INVALID.into());
        }
        for (index, row) in rows.iter().enumerate() {
            if self.count >= LIMIT {
                return Err(LARGE.into());
            }
            if let Some(cursor) = self.pages.marker(row)? {
                if index == 0 || index + 1 != rows.len() {
                    return Err(INVALID.into());
                }
                self.next = Some(cursor);
                break;
            }
            self.count += 1;
            let track = if let Some(item) = row.get("playlistVideoRenderer") {
                if item["isPlayable"] == false {
                    continue;
                }
                catalog::video(item)
            } else {
                let item = &row["lockupViewModel"];
                if item["isPlayable"] == false {
                    continue;
                }
                catalog::lockup(item)
            };
            self.tracks.push(track.ok_or(INVALID)?);
        }
        Ok(())
    }

    fn finish(self) -> Result<Vec<Track>, String> {
        if self.next.is_some() || self.expected.is_some_and(|n| n != self.count) {
            return Err(INVALID.into());
        }
        if self.tracks.is_empty() {
            return Err("Нет доступных записей в плейлисте".into());
        }
        Ok(self.tracks)
    }
}

fn entries<'a>(data: &'a Value, id: &str) -> Result<&'a Value, String> {
    let header = &data["header"]["playlistHeaderRenderer"];
    if header["privacy"].as_str().is_some_and(|p| p != "PUBLIC")
        || header["playlistId"].as_str().is_some_and(|s| s != id)
    {
        return Err("Плейлист недоступен".into());
    }
    let tabs = data["contents"]["twoColumnBrowseResultsRenderer"]["tabs"]
        .as_array()
        .ok_or("YouTube не вернул содержимое плейлиста")?;
    let sections = tabs
        .iter()
        .filter_map(|tab| {
            tab["tabRenderer"]["content"]["sectionListRenderer"]["contents"].as_array()
        })
        .flatten()
        .filter_map(|section| section.get("itemSectionRenderer"));
    for section in sections {
        let Some(items) = section["contents"].as_array() else {
            continue;
        };
        if let Some(list) = items
            .iter()
            .find_map(|row| row.get("playlistVideoListRenderer"))
        {
            if list["playlistId"].as_str().is_some_and(|value| value != id) {
                return Err(INVALID.into());
            }
            return Ok(list);
        }
        // The outer section also has a cursor, but it belongs to recommendations.
        if section["targetId"] == id {
            return Ok(section);
        }
    }
    Err("Плейлист не найден или недоступен".into())
}
