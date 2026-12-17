mod track;

use super::{api::Api, links};
use crate::core::Track;
use crate::plugins::providers::release;
use serde_json::Value;
use std::ops::Range;
pub(super) use track::{artists, identifier, parse, text};

#[cfg(test)]
#[path = "../../../../tests/plugins/providers/yandex/catalog.rs"]
mod tests;

const SEARCH_LIMIT: usize = 200;
const INVALID_PAGE: &str = "Яндекс Музыка вернула некорректную страницу поиска";
const INVALID_LIST: &str = "Яндекс Музыка вернула неполный или некорректный плейлист";

pub(super) async fn search(
    api: &Api,
    query: &str,
    offset: usize,
    limit: usize,
) -> Result<Vec<Track>, String> {
    search_by(api, query, offset, limit, "track", parse).await
}

fn dated_track(row: &Value) -> Option<release::DatedTrack> {
    let date = row["albums"][0]["year"]
        .as_u64()
        .filter(|n| (1..=9999).contains(n))
        .map(|year| (year as u16, 0, 0));
    Some((date, parse(row)?))
}

pub(super) async fn discover(
    api: &Api,
    artist: &str,
    offset: usize,
    limit: usize,
) -> Result<Vec<Track>, String> {
    let rows = search_by(api, artist, offset, limit, "track", dated_track).await?;
    Ok(release::newest_first(rows))
}

pub(super) async fn search_by<T>(
    api: &Api,
    query: &str,
    offset: usize,
    limit: usize,
    kind: &str,
    parse: impl Fn(&Value) -> Option<T>,
) -> Result<Vec<T>, String> {
    let query = query.trim();
    if query.is_empty() || limit == 0 || offset >= SEARCH_LIMIT {
        return Ok(Vec::new());
    }
    if query.len() > 1024 || query.chars().any(char::is_control) || query.contains("//") {
        return Err("Недопустимый поисковый запрос".into());
    }
    let end = offset.saturating_add(limit).min(SEARCH_LIMIT);
    let size = limit.min(100);
    let mut items = Vec::with_capacity(end - offset);
    for page in offset / size..end.div_ceil(size) {
        let params = [
            ("text", query),
            ("type", kind),
            ("page", &page.to_string()),
            ("page-size", &size.to_string()),
        ];
        let result = api.get("/search", &params).await?;
        let start = page * size;
        let range = offset.saturating_sub(start)..(end - start).min(size);
        let rows = search_page(&result, kind, page, size, range)?;
        items.extend(rows.iter().filter_map(&parse));
    }
    Ok(items)
}

fn search_page<'a>(
    result: &'a Value,
    kind: &str,
    page: usize,
    size: usize,
    range: Range<usize>,
) -> Result<&'a [Value], String> {
    if result["page"] != page || result["perPage"] != size || result["type"] != kind {
        return Err(INVALID_PAGE.into());
    }
    let group = match kind {
        "track" => &result["tracks"],
        "album" => &result["albums"],
        "artist" => &result["artists"],
        _ => return Err(INVALID_PAGE.into()),
    };
    if group.is_null() {
        return Ok(&[]);
    }
    let rows = group["results"].as_array().ok_or(INVALID_PAGE)?;
    Ok(rows
        .get(range.start..range.end.min(rows.len()))
        .unwrap_or_default())
}

pub(super) async fn metadata(api: &Api, id: &str) -> Result<Track, String> {
    let id = id.strip_prefix("yandex:").unwrap_or(id);
    if !links::valid_id(id) {
        return Err("Неверный идентификатор трека Яндекс Музыки".into());
    }
    metadata_track(&api.get(&format!("/tracks/{id}"), &[]).await?, id)
}

fn metadata_track(result: &Value, id: &str) -> Result<Track, String> {
    let Some([item]) = result.as_array().map(Vec::as_slice) else {
        return Err("Яндекс Музыка не вернула данные трека".into());
    };
    parse(item)
        .filter(|t| t.source_id == id)
        .ok_or_else(|| "Трек Яндекс Музыки недоступен".into())
}

pub(super) async fn recommendations(api: &Api) -> Result<Vec<Track>, String> {
    let result = api.get("/landing3/chart", &[]).await?;
    collection(&result["chart"], None)
}

pub(super) async fn playlist(api: &Api, id: &str) -> Result<Vec<Track>, String> {
    if !links::valid_playlist(id) {
        return Err("Неверный идентификатор плейлиста Яндекс Музыки".into());
    }
    let path = match id.split_once('/') {
        Some((user, kind)) => format!("/users/{user}/playlists/{kind}"),
        None => format!("/playlist/{id}"),
    };
    collection(&api.get(&path, &[]).await?, Some(id))
}

fn matches_playlist(data: &Value, id: &str) -> bool {
    let Some((owner, kind)) = id.split_once('/') else {
        return data["playlistUuid"]
            .as_str()
            .is_some_and(|uuid| uuid.eq_ignore_ascii_case(id));
    };
    let same_owner = data["owner"]["login"]
        .as_str()
        .is_some_and(|login| login.eq_ignore_ascii_case(owner))
        || owner.parse::<u64>().is_ok_and(|uid| data["uid"] == uid);
    same_owner && kind.parse::<u64>().is_ok_and(|kind| data["kind"] == kind)
}

fn collection(data: &Value, id: Option<&str>) -> Result<Vec<Track>, String> {
    if id.is_some_and(|id| !matches_playlist(data, id)) {
        return Err(INVALID_LIST.into());
    }
    let rows = data["tracks"].as_array().ok_or(INVALID_LIST)?;
    if rows.len() > 500 || data["trackCount"].as_u64().is_some_and(|n| n > 500) {
        return Err("В плейлисте Яндекс Музыки больше 500 записей".into());
    }
    if data["trackCount"] != rows.len() {
        return Err(INVALID_LIST.into());
    }
    let mut tracks = Vec::with_capacity(rows.len());
    for row in rows {
        let item = row.get("track").ok_or(INVALID_LIST)?;
        if item.is_null() || item["available"] == false {
            continue;
        }
        tracks.push(parse(item).ok_or(INVALID_LIST)?);
    }
    if tracks.is_empty() {
        return Err("Нет доступных записей в плейлисте Яндекс Музыки".into());
    }
    Ok(tracks)
}
