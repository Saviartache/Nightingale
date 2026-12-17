mod data;
mod lists;

use super::{api::Api, artwork, links};
use crate::core::Track;
use crate::plugins::providers::{CatalogItem, CatalogKind, CatalogPage, release};
pub(super) use lists::{browse, playlist};
use reqwest::Url;
use serde_json::Value;

#[cfg(test)]
#[path = "../../../../tests/plugins/providers/spotify/catalog.rs"]
mod tests;

const INVALID: &str = "Spotify вернул неполные данные каталога";
const SEARCH_LIMIT: usize = 200;
const SEARCH_PAGE: usize = 10;

pub(super) async fn search(
    api: &Api,
    query: &str,
    offset: usize,
    limit: usize,
) -> Result<Vec<Track>, String> {
    search_by(api, query, offset, limit, "track", data::track).await
}

fn dated_track(row: &Value) -> Option<release::DatedTrack> {
    let date = row["album"]["release_date"]
        .as_str()
        .and_then(release::date);
    Some((date, data::track(row)?))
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

pub(super) async fn search_catalog(
    api: &Api,
    kind: CatalogKind,
    query: &str,
    offset: usize,
    limit: usize,
) -> Result<Vec<CatalogItem>, String> {
    match kind {
        CatalogKind::Artist => search_by(api, query, offset, limit, "artist", data::artist).await,
        CatalogKind::Album => search_by(api, query, offset, limit, "album", data::album).await,
    }
}

fn validate_query(query: &str) -> Result<(), String> {
    if query.len() > 1000
        || query.chars().count() > 250
        || query.chars().any(char::is_control)
        || matches!(query, "." | "..")
        || query.contains("//")
        || query.contains('\\')
        || query.split_whitespace().any(|part| {
            Url::parse(part).is_ok()
                || part
                    .split_once(['/', '?', '#'])
                    .is_some_and(|(host, _)| host.contains('.'))
        })
    {
        return Err("Недопустимый поисковый запрос Spotify".into());
    }
    Ok(())
}

async fn search_by<T>(
    api: &Api,
    query: &str,
    offset: usize,
    limit: usize,
    kind: &str,
    parse: impl Fn(&Value) -> Option<T>,
) -> Result<Vec<T>, String> {
    let end = offset.saturating_add(limit).min(SEARCH_LIMIT);
    if offset >= end || query.trim().is_empty() {
        return Ok(Vec::new());
    }
    validate_query(query)?;
    let group = format!("{kind}s");
    let mut result = Vec::with_capacity(end - offset);
    for start in (offset..end).step_by(SEARCH_PAGE) {
        let size = (end - start).min(SEARCH_PAGE);
        let params = [
            ("q", query.trim()),
            ("type", kind),
            ("limit", &size.to_string()),
            ("offset", &start.to_string()),
        ];
        let response = api.get("/v1/search", &params).await?;
        let page = &response[&group];
        let rows = items(page, start, size)?;
        result.extend(rows.iter().filter_map(&parse));
        if rows.len() < size || page["next"].is_null() {
            break;
        }
    }
    Ok(result)
}

fn items(page: &Value, offset: usize, limit: usize) -> Result<&[Value], String> {
    let rows = page["items"].as_array().ok_or(INVALID)?;
    if page["offset"] != offset || page["limit"] != limit || rows.len() > limit {
        return Err(INVALID.into());
    }
    Ok(rows)
}

pub(super) async fn recommendations(api: &Api) -> Result<Vec<Track>, String> {
    let page = api.get("/v1/me/top/tracks", &[("limit", "20")]).await?;
    Ok(items(&page, 0, 20)?
        .iter()
        .filter_map(data::track)
        .collect())
}

pub(super) async fn metadata(api: &Api, id: &str) -> Result<Track, String> {
    let link = links::Link::from_id(id)
        .filter(|link| link.kind == "track")
        .ok_or("Неверный идентификатор трека Spotify")?;
    let row = api.get(&format!("/v1/tracks/{}", link.id), &[]).await?;
    metadata_track(&row, link.id)
}

fn metadata_track(row: &Value, id: &str) -> Result<Track, String> {
    if row["id"] != id {
        return Err("Spotify вернул другой трек".into());
    }
    data::track(row).ok_or_else(|| "Трек Spotify недоступен".into())
}
