use reqwest::{Client, Url};
use serde_json::Value;

use super::{HOSTS, catalog::video, identifier, page, parse_url};
use crate::core::Track;

#[cfg(test)]
#[path = "../../../../tests/plugins/providers/playlist.rs"]
mod tests;

fn valid_playlist(id: &str) -> bool {
    (1..=128).contains(&id.len()) && identifier(id)
}

pub fn playlist_link(link: &str) -> Option<String> {
    from_url(&parse_url(link)?)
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
    page::initial(client, url, move |data| parse(data, &id)).await
}

fn parse(data: &Value, id: &str) -> Result<Vec<Track>, String> {
    let header = &data["header"]["playlistHeaderRenderer"];
    if header["privacy"].as_str().is_some_and(|p| p != "PUBLIC")
        || header["playlistId"].as_str().is_some_and(|s| s != id)
    {
        return Err("Плейлист недоступен".into());
    }
    let tabs = data["contents"]["twoColumnBrowseResultsRenderer"]["tabs"]
        .as_array()
        .ok_or("YouTube не вернул содержимое плейлиста")?;
    let list = tabs
        .iter()
        .filter_map(|tab| {
            tab["tabRenderer"]["content"]["sectionListRenderer"]["contents"].as_array()
        })
        .flatten()
        .filter_map(|section| section["itemSectionRenderer"]["contents"].as_array())
        .flatten()
        .find_map(|item| item["playlistVideoListRenderer"]["contents"].as_array())
        .ok_or("Плейлист не найден или недоступен")?;
    if list.len() > 500
        || list
            .iter()
            .any(|v| v.get("continuationItemRenderer").is_some())
    {
        return Err(
            "YouTube показал только часть плейлиста. Выберите более короткий список".into(),
        );
    }
    let tracks: Vec<_> = list
        .iter()
        .filter_map(|item| video(&item["playlistVideoRenderer"]))
        .collect();
    if tracks.is_empty() {
        return Err("Нет доступных записей в плейлисте".into());
    }
    Ok(tracks)
}
