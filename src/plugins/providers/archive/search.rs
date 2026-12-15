use super::{Album, ArchiveProvider, NAME, links, web};
use crate::core::Track;
use futures::future::join_all;
use reqwest::Url;
use serde_json::Value;
use std::sync::Arc;
use std::time::Duration;

const COLLECTION: &str = concat!(
    "mediatype:audio AND (collection:netlabels OR collection:freemusicarchive) ",
    "AND format:\"VBR MP3\" AND licenseurl:* AND NOT access-restricted-item:true"
);
const MAX_TRACKS: usize = 200;
const MAX_ALBUMS: usize = 3;
const INVALID: &str = "Некорректный ответ поиска Internet Archive";

impl ArchiveProvider {
    pub(super) async fn find(
        &self,
        query: Option<&str>,
        offset: usize,
        limit: usize,
    ) -> Result<Vec<Track>, String> {
        if offset >= MAX_TRACKS || limit == 0 || query == Some("") {
            return Ok(Vec::new());
        }
        let phrase = match query {
            Some(raw) => words(raw)?,
            None => String::new(),
        };
        let albums = tokio::time::timeout(Duration::from_secs(18), self.matches(&phrase))
            .await
            .map_err(|_| "Истекло время поиска в Internet Archive")??;
        Ok(page(&albums, &phrase, offset, limit))
    }

    // Archive indexes releases. Expand only the first three to bound metadata requests.
    async fn matches(&self, phrase: &str) -> Result<Vec<Arc<Album>>, String> {
        let mut query = COLLECTION.to_owned();
        if !phrase.is_empty() {
            query.push_str(&format!(" AND \"{phrase}\""));
        }
        let mut url = Url::parse("https://archive.org/advancedsearch.php").expect("static URL");
        url.query_pairs_mut()
            .append_pair("q", &query)
            .append_pair("fl[]", "identifier")
            .append_pair("rows", &MAX_ALBUMS.to_string())
            .append_pair("sort[]", "downloads desc")
            .append_pair("sort[]", "identifier asc")
            .append_pair("output", "json");
        let text = web::fetch(self.client.get(url), NAME, 64 * 1024).await?;
        let ids = identifiers(&text)?;
        let calls = ids.iter().map(|id| self.album(id));
        let mut albums = Vec::new();
        let mut error = None;
        for result in join_all(calls).await {
            match result {
                Ok(album) => albums.push(album),
                Err(e) => error = Some(e),
            }
        }
        if albums.is_empty()
            && let Some(e) = error
        {
            return Err(e);
        }
        Ok(albums)
    }
}

fn words(raw: &str) -> Result<String, String> {
    if raw.len() > 512
        || raw.chars().any(char::is_control)
        || raw.contains("//")
        || Url::parse(raw).is_ok()
    {
        return Err("Недопустимый поисковый запрос".into());
    }
    let tokens = raw
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>();
    if tokens.is_empty() {
        return Err("Укажите название или исполнителя".into());
    }
    Ok(tokens.join(" ").to_lowercase())
}

pub(super) fn identifiers(text: &str) -> Result<Vec<String>, String> {
    let data: Value = serde_json::from_str(text).map_err(|_| INVALID)?;
    let docs = data["response"]["docs"].as_array().ok_or(INVALID)?;
    let mut ids = Vec::new();
    for doc in docs.iter().take(MAX_ALBUMS) {
        let id = doc["identifier"].as_str().ok_or(INVALID)?;
        if links::identifier(id) && !ids.iter().any(|known| known == id) {
            ids.push(id.to_owned());
        }
    }
    Ok(ids)
}

pub(super) fn page(albums: &[Arc<Album>], phrase: &str, offset: usize, limit: usize) -> Vec<Track> {
    let max = albums.iter().map(|a| a.tracks.len()).max().unwrap_or(0);
    (0..max)
        .flat_map(|i| albums.iter().filter_map(move |a| a.tracks.get(i)))
        .filter(|t| {
            if phrase.is_empty() {
                return true;
            }
            let fields = format!("{} {} {}", t.artist, t.title, t.album).to_lowercase();
            phrase.split_whitespace().all(|word| fields.contains(word))
        })
        .take(MAX_TRACKS)
        .skip(offset)
        .take(limit)
        .cloned()
        .collect()
}
