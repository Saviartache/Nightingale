mod album;
mod artist;
mod search;
mod song;

use super::{CatalogItem, CatalogKind, CatalogPage, catalog::text, identifier, page, playlist};
use reqwest::{Client, Url, header};
pub(super) use search::Search;
use serde_json::{Value, json};
pub(super) use song::Songs;
use std::collections::HashSet;
use std::time::Duration;

#[cfg(test)]
#[path = "../../../../../tests/plugins/providers/youtube/music.rs"]
mod tests;

const SEARCH: &str = "https://music.youtube.com/youtubei/v1/search?prettyPrint=false";
const BROWSE: &str = "https://music.youtube.com/youtubei/v1/browse?prettyPrint=false";
const RESOLVE: &str =
    "https://music.youtube.com/youtubei/v1/navigation/resolve_url?prettyPrint=false";
const INVALID: &str = "YouTube Music вернул неполные данные каталога";
const UNAVAILABLE: &str = "Страница YouTube Music недоступна";
const VERSION: &str = "1.20261215.01.00";

fn valid(kind: CatalogKind, id: &str) -> bool {
    identifier(id)
        && match kind {
            CatalogKind::Artist => {
                (id.starts_with("UC") && id.len() == 24)
                    || (id.starts_with("MPLA") && (5..=128).contains(&id.len()))
            }
            CatalogKind::Album => id.starts_with("MPRE") && (5..=128).contains(&id.len()),
        }
}

fn handle(id: &str) -> bool {
    let Some(name) = id
        .strip_prefix('@')
        .filter(|s| (1..=384).contains(&s.len()))
    else {
        return false;
    };
    // URL paths escape non-ASCII names. Reject malformed escapes and encoded delimiters.
    let mut bytes = name.bytes();
    while let Some(c) = bytes.next() {
        if c == b'%' {
            if !matches!(bytes.next(), Some(b'8'..=b'9' | b'A'..=b'F' | b'a'..=b'f'))
                || !bytes.next().is_some_and(|b| b.is_ascii_hexdigit())
            {
                return false;
            }
        } else if !c.is_ascii_alphanumeric() && !matches!(c, b'_' | b'-' | b'.') {
            return false;
        }
    }
    true
}

fn album_list(id: &str) -> bool {
    id.starts_with("OLAK5uy_") && (9..=128).contains(&id.len()) && identifier(id)
}

fn release_year(subtitle: &str) -> Option<u16> {
    let last = subtitle.rsplit(" • ").next()?.trim();
    (last.len() == 4 && last.bytes().all(|b| b.is_ascii_digit()))
        .then(|| last.parse().ok())
        .flatten()
}

pub(super) fn from_url(url: &Url) -> Option<CatalogItem> {
    if !matches!(
        url.domain()?,
        "music.youtube.com" | "www.youtube.com" | "youtube.com"
    ) {
        return None;
    }
    let path = url.path().strip_prefix('/')?.trim_end_matches('/');
    let (kind, id) = if let Some(id) = path.strip_prefix("browse/") {
        let kind = [CatalogKind::Album, CatalogKind::Artist]
            .into_iter()
            .find(|&k| valid(k, id))?;
        (kind, id.into())
    } else if let Some(id) = path.strip_prefix("channel/") {
        valid(CatalogKind::Artist, id).then_some((CatalogKind::Artist, id.into()))?
    } else if handle(path) {
        (CatalogKind::Artist, path.into())
    } else {
        let list = playlist::from_url(url)?;
        album_list(&list).then_some((CatalogKind::Album, list))?
    };
    Some(CatalogItem {
        kind,
        id,
        title: String::new(),
        subtitle: String::new(),
        year: None,
    })
}

pub(super) async fn browse(client: &Client, item: CatalogItem) -> Result<CatalogPage, String> {
    let id = if valid(item.kind, &item.id) {
        item.id
    } else {
        let url = match item.kind {
            CatalogKind::Artist if handle(&item.id) => {
                format!("https://music.youtube.com/{}", item.id)
            }
            CatalogKind::Album if album_list(&item.id) => {
                format!("https://music.youtube.com/playlist?list={}", item.id)
            }
            _ => return Err("Недопустимая ссылка YouTube Music".into()),
        };
        let data = request(client, RESOLVE, json!({"url":url})).await?;
        data["endpoint"]["browseEndpoint"]["browseId"]
            .as_str()
            .filter(|id| valid(item.kind, id))
            .ok_or(UNAVAILABLE)?
            .to_owned()
    };
    let data = request(client, BROWSE, json!({"browseId":id})).await?;
    match item.kind {
        CatalogKind::Artist => artist::read(client, data).await,
        CatalogKind::Album => album::read(client, data).await,
    }
}

async fn request(
    client: &Client,
    endpoint: &'static str,
    mut body: Value,
) -> Result<Value, String> {
    body["context"] = json!({"client":{
        "clientName":"WEB_REMIX", "clientVersion":VERSION, "hl":"ru"
    }});
    let request = client
        .post(endpoint)
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::ACCEPT_ENCODING, "gzip")
        .timeout(Duration::from_secs(12))
        .body(body.to_string());
    let response = crate::network::get(request)
        .await
        .map_err(|_| "Не удалось получить каталог YouTube Music")?;
    if !response.status().is_success() {
        return Err(format!("{UNAVAILABLE} · HTTP {}", response.status()));
    }
    let data = page::document(response, 8 * 1024 * 1024).await?;
    tokio::task::spawn_blocking(move || serde_json::from_slice(&data))
        .await
        .map_err(|_| INVALID)?
        .map_err(|_| INVALID.into())
}

#[derive(Default)]
struct Cursors(HashSet<String>);

impl Cursors {
    fn next(&mut self, shelf: &Value) -> Result<Option<String>, String> {
        let Some(tokens) = shelf.get("continuations") else {
            return Ok(None);
        };
        let token = match tokens.as_array().map(Vec::as_slice) {
            Some([]) => return Ok(None),
            Some([one]) => one["nextContinuationData"]["continuation"]
                .as_str()
                .filter(|s| {
                    (1..=8192).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_graphic())
                })
                .ok_or(INVALID)?,
            _ => return Err(INVALID.into()),
        };
        if self.0.len() >= 16 || !self.0.insert(token.to_owned()) {
            return Err(INVALID.into());
        }
        Ok(Some(token.to_owned()))
    }
}

fn column(row: &Value, index: usize) -> &Value {
    &row["flexColumns"][index]["musicResponsiveListItemFlexColumnRenderer"]["text"]
}
