mod matching;
mod page;
mod search;
mod sheet;
pub(crate) mod timing;

use crate::plugins::providers::web;
use reqwest::{Client, header};
use search::Query;
pub(crate) use sheet::Cue;
use sheet::Sheet;
use std::time::Duration;

#[cfg(test)]
#[path = "../../tests/lyrics/mod.rs"]
mod tests;

const INVALID: &str = "Genius вернул неполные данные";

#[derive(Clone, Debug)]
pub(crate) struct Song {
    pub title: String,
    pub artist: String,
    pub url: String,
    pub lyrics: Sheet,
}

pub(crate) fn search_url(title: &str, artist: &str) -> Option<reqwest::Url> {
    Query::new(title, artist)?.url("https://genius.com/search")
}

pub(crate) async fn lookup(
    client: &Client,
    title: &str,
    artist: &str,
) -> Result<Option<Song>, String> {
    let Some(query) = Query::new(title, artist) else {
        return Ok(None);
    };
    tokio::time::timeout(Duration::from_secs(18), receive(client, query))
        .await
        .map_err(|_| "Истекло время ожидания ответа Genius")?
}

async fn receive(client: &Client, query: Query<'_>) -> Result<Option<Song>, String> {
    for url in query.searches() {
        let request = client.get(url).header(header::ACCEPT, "application/json");
        let data = web::fetch(request, "Genius", 512 * 1024).await?;
        if let Some(song) = query.best(&data)? {
            drop(data);
            return load_song(client, song).await;
        }
    }
    Ok(None)
}

async fn load_song(client: &Client, mut song: Song) -> Result<Option<Song>, String> {
    let request = client.get(&song.url).header(header::ACCEPT, "text/html");
    let html = web::fetch(request, "Genius", 4 * 1024 * 1024).await?;
    tokio::task::spawn_blocking(move || {
        let text = page::extract(&html)?;
        song.lyrics = Sheet::from(text.as_str());
        (!song.lyrics.lines.is_empty()).then_some(song)
    })
    .await
    .map_err(|_| INVALID.into())
}
