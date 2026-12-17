mod align;

use super::{matching::Target, search::Query};
use crate::plugins::providers::web;
use reqwest::{Client, Url, header};
use serde::Deserialize;
use std::time::Duration;

#[cfg(test)]
#[path = "../../tests/lyrics/timing.rs"]
mod tests;

const CLIENT: &str = concat!(
    "Nightingale v",
    env!("CARGO_PKG_VERSION"),
    " (https://github.com/Saviartache/Nightingale)"
);

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Record {
    track_name: String,
    artist_name: String,
    duration: f64,
    instrumental: bool,
    synced_lyrics: String,
}

pub(crate) async fn lookup(
    client: &Client,
    title: &str,
    artist: &str,
    duration_ms: u64,
    lines: &[String],
) -> Option<Vec<u64>> {
    if lines.is_empty() {
        return None;
    }
    let request = client
        .get(endpoint(title, artist, duration_ms)?)
        .header(header::USER_AGENT, CLIENT)
        .header(header::ACCEPT, "application/json");
    let fetch = web::fetch(request, "LRCLIB", 512 * 1024);
    let json = tokio::time::timeout(Duration::from_secs(5), fetch)
        .await
        .ok()?
        .ok()?;
    parse(&json, title, artist, duration_ms, lines)
}

fn endpoint(title: &str, artist: &str, duration_ms: u64) -> Option<Url> {
    let query = Query::new(title, artist)?;
    let lead = crate::artists::names(query.artist).next()?;
    let mut url = Url::parse_with_params(
        "https://lrclib.net/api/get",
        [("track_name", query.title), ("artist_name", lead)],
    )
    .ok()?;
    if duration_ms != 0 {
        let seconds = duration_ms.checked_add(500)? / 1000;
        if !(1..=3600).contains(&seconds) {
            return None;
        }
        url.query_pairs_mut()
            .append_pair("duration", &seconds.to_string());
    }
    Some(url)
}

fn parse(
    json: &str,
    title: &str,
    artist: &str,
    duration_ms: u64,
    lines: &[String],
) -> Option<Vec<u64>> {
    let record: Record = serde_json::from_str(json).ok()?;
    if record.instrumental
        || !(1.0..=3600.0).contains(&record.duration)
        || record.track_name.len() > 512
        || record.artist_name.len() > 512
    {
        return None;
    }
    let recorded = (record.duration * 1000.0).round() as u64;
    let end = if duration_ms == 0 {
        recorded
    } else {
        duration_ms
    };
    if end.abs_diff(recorded) > 2500 {
        return None;
    }
    let query = Query::new(title, artist)?;
    Target::new(query.title, query.artist).rank(&record.track_name, &record.artist_name)?;
    align::starts(&record.synced_lyrics, lines, end)
}
