use super::{YouTubeMusicProvider, page, parse_url, stream, track_id};
use crate::core::Track;
use reqwest::{Client, Url};
use serde::Deserialize;
use serde_json::Value;

#[cfg(test)]
#[path = "../../../../tests/plugins/providers/captions.rs"]
mod tests;

const MAX_BYTES: usize = 512 * 1024;

impl YouTubeMusicProvider {
    pub(crate) async fn captions(
        client: &Client,
        track: &Track,
    ) -> Result<Vec<(u64, String)>, String> {
        let url = stream::player(client, track_id(track)?, |data, id, _| {
            stream::streaming_data(data)?;
            Ok(select(data, id))
        })
        .await?;
        let Some(url) = url else {
            return Ok(Vec::new());
        };
        let data = page::request(client, url, "application/json", MAX_BYTES).await?;
        if data.trim().is_empty() {
            return Ok(Vec::new());
        }
        tokio::task::spawn_blocking(move || parse(&data))
            .await
            .map_err(|_| "Не удалось прочитать субтитры YouTube")?
    }
}

fn select(data: &Value, id: &str) -> Option<Url> {
    let tracks = data
        .pointer("/captions/playerCaptionsTracklistRenderer/captionTracks")?
        .as_array()?;
    tracks
        .iter()
        .take(128)
        .filter_map(|track| {
            let url = address(track["baseUrl"].as_str()?, id)?;
            let rank = (track["kind"] == "asr", track["languageCode"] != "ru");
            Some((rank, url))
        })
        .min_by_key(|(rank, _)| *rank)
        .map(|(_, url)| url)
}

fn address(raw: &str, id: &str) -> Option<Url> {
    let mut url = parse_url(raw)?;
    if url.domain()? != "www.youtube.com"
        || url.path() != "/api/timedtext"
        || url.fragment().is_some()
    {
        return None;
    }
    let mut ids = url.query_pairs().filter(|(key, _)| key == "v");
    if ids.next()?.1 != id || ids.next().is_some() {
        return None;
    }
    let mut formats = url.query_pairs().filter(|(key, _)| key == "fmt");
    if let Some((_, fmt)) = formats.next() {
        return (fmt == "json3" && formats.next().is_none()).then_some(url);
    }
    url.query_pairs_mut().append_pair("fmt", "json3");
    Some(url)
}

#[derive(Deserialize)]
struct Captions {
    events: Vec<Event>,
}

#[derive(Deserialize)]
struct Event {
    #[serde(rename = "tStartMs")]
    start: Option<u64>,
    #[serde(default)]
    segs: Vec<Segment>,
}

#[derive(Deserialize)]
struct Segment {
    #[serde(default)]
    utf8: String,
}

fn parse(data: &str) -> Result<Vec<(u64, String)>, String> {
    let captions: Captions =
        serde_json::from_str(data).map_err(|_| "Неверный формат субтитров YouTube")?;
    let mut lines = Vec::new();
    for event in captions.events {
        let Some(start) = event.start else {
            continue;
        };
        let text: String = event.segs.into_iter().map(|s| s.utf8).collect();
        let text = text.trim();
        if !text.is_empty() {
            lines.push((start, text.to_owned()));
        }
    }
    lines.sort_by_key(|(start, _)| *start);
    Ok(lines)
}
