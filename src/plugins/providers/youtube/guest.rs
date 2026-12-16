use super::{audio_error, page};
use reqwest::{Client, RequestBuilder, header};
use serde::Deserialize;
use serde_json::{Deserializer, Value, json};
use std::time::Duration;

#[cfg(test)]
#[path = "../../../../tests/plugins/providers/guest.rs"]
mod tests;

const ENDPOINT: &str = "https://www.youtube.com/youtubei/v1/player?prettyPrint=false";
const VERSION: &str = "1.02";
const MAX_REPLY: usize = 2 * 1024 * 1024;
const INVALID: &str = "Не удалось прочитать ответ проигрывателя YouTube";

pub(super) enum Error {
    Transport(&'static str),
    Player(String),
}

#[derive(Deserialize)]
struct Config {
    #[serde(rename = "VISITOR_DATA")]
    visitor: Option<String>,
    #[serde(rename = "INNERTUBE_CONTEXT", default)]
    context: Value,
}

fn valid(value: &str) -> bool {
    (1..=4096).contains(&value.len())
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-' | b'.' | b'%' | b'='))
}

// Keep the anonymous context local to the watch page and its player request.
pub(super) fn visitor(data: &Value, html: &str) -> Option<String> {
    if let Some(value) = data["responseContext"]["visitorData"]
        .as_str()
        .filter(|v| valid(v))
    {
        return Some(value.to_owned());
    }
    html.match_indices("ytcfg.set(")
        .map(|(start, marker)| html[start + marker.len()..].trim_start())
        .filter(|input| input.starts_with('{'))
        .take(4)
        .find_map(|input| {
            let config = Deserializer::from_str(input)
                .into_iter::<Config>()
                .next()?
                .ok()?;
            config.context["client"]["visitorData"]
                .as_str()
                .or(config.visitor.as_deref())
                .filter(|v| valid(v))
                .map(str::to_owned)
        })
}

fn request(client: &Client, id: &str, visitor: &str) -> RequestBuilder {
    let payload = json!({
        "videoId": id,
        "context": { "client": {
            "clientName": "VISIONOS",
            "clientVersion": VERSION,
            "visitorData": visitor
        }}
    });
    client
        .post(ENDPOINT)
        .header(header::ACCEPT_ENCODING, "gzip")
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::ORIGIN, "https://www.youtube.com")
        .header("X-YouTube-Client-Name", "101")
        .header("X-YouTube-Client-Version", VERSION)
        .body(payload.to_string())
}

pub(super) async fn player(client: &Client, id: &str, visitor: &str) -> Result<Value, Error> {
    let bytes = tokio::time::timeout(Duration::from_secs(18), async {
        let response = crate::network::get(request(client, id, visitor))
            .await
            .map_err(|error| Error::Transport(audio_error(error)))?;
        if !response.status().is_success() {
            return Err(Error::Player(format!(
                "Проигрыватель YouTube недоступен · HTTP {}",
                response.status().as_u16()
            )));
        }
        page::document(response, MAX_REPLY)
            .await
            .map_err(Error::Player)
    })
    .await
    .map_err(|_| Error::Transport(super::TIMEOUT))??;
    tokio::task::spawn_blocking(move || serde_json::from_slice(&bytes))
        .await
        .map_err(|_| Error::Player(INVALID.into()))?
        .map_err(|_| Error::Player(INVALID.into()))
}
