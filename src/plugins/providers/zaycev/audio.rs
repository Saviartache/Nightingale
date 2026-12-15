use super::{AudioSource, INVALID, SERVICE, Site, Track, Url, links, web};
use crate::config::network::zaycev_cdn;
use crate::core::PlaybackSource;
use crate::network::public_url;
use reqwest::header;
use serde_json::Value;
use std::time::Duration;

const LIMIT: usize = 16 * 1024;
const UNAVAILABLE: &str = "Не удалось получить аудио Zaycev.net";

#[derive(Clone, Copy)]
pub(super) enum Purpose {
    Play,
    Download,
}

impl Site {
    pub(super) async fn audio(
        &self,
        track: Track,
        purpose: Purpose,
    ) -> Result<Vec<AudioSource>, String> {
        let id = links::track_id(&track)?;
        let url = tokio::time::timeout(Duration::from_secs(18), self.resolve(id, purpose))
            .await
            .map_err(|_| "Истекло время ожидания аудио Zaycev.net")??;
        Ok(vec![AudioSource {
            download: matches!(purpose, Purpose::Download).then(|| url.clone()),
            playback: PlaybackSource::Direct("zaycev", url),
            format: "mp3".into(),
            quality: track.quality,
        }])
    }

    async fn resolve(&self, id: u64, purpose: Purpose) -> Result<String, String> {
        let request = self
            .client
            .post(self.url("/api/external/track/filezmeta"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(format!(r#"{{"trackIds":[{id}],"subscription":false}}"#));
        let data = web::fetch(request, SERVICE, LIMIT).await?;
        let response: Value = serde_json::from_str(&data).map_err(|_| INVALID)?;
        let token = permit(&response, id, purpose)?;
        let action = match purpose {
            Purpose::Play => "play",
            Purpose::Download => "download",
        };
        let endpoint = self.url(&format!("/api/external/track/{action}/{token}"));
        let body = web::fetch(self.client.get(endpoint), SERVICE, LIMIT).await?;
        let url = match purpose {
            Purpose::Download => media(body.trim(), id)?,
            Purpose::Play => self.stream(&body, id).await?,
        };
        // The CDN returns 200 to HEAD, but GET selects a regional audio server.
        let request = self.client.get(&url).header(header::RANGE, "bytes=0-0");
        let response = crate::network::get(request)
            .await
            .map_err(|_| UNAVAILABLE)?;
        if response.status().is_success() {
            return Ok(url);
        }
        edge(&url, location(&response)?)
    }

    async fn stream(&self, body: &str, id: u64) -> Result<String, String> {
        let data: Value = serde_json::from_str(body).map_err(|_| INVALID)?;
        let url = handoff(self, data["url"].as_str().ok_or(UNAVAILABLE)?, id)?;
        // The shared client disables redirects. Accept only this track's CDN destination.
        let response = crate::network::get(self.client.head(url))
            .await
            .map_err(|_| UNAVAILABLE)?;
        media(location(&response)?, id)
    }
}

fn location(response: &reqwest::Response) -> Result<&str, String> {
    if !response.status().is_redirection() {
        return Err(format!("{UNAVAILABLE} · HTTP {}", response.status()));
    }
    response
        .headers()
        .get(header::LOCATION)
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| UNAVAILABLE.to_owned())
}

fn edge(source: &str, target: &str) -> Result<String, String> {
    let url = public_url(target)?;
    if !url.domain().is_some_and(zaycev_cdn)
        || url.domain() == Some("zaycev.cdn.zerocdn.com")
        || url.path() != public_url(source)?.path()
    {
        return Err(INVALID.into());
    }
    Ok(url.into())
}

fn permit(data: &Value, id: u64, purpose: Purpose) -> Result<&str, String> {
    let entries = data["tracks"].as_array().ok_or(INVALID)?;
    let [entry] = entries.as_slice() else {
        return Err(UNAVAILABLE.into());
    };
    if entry["id"] != id {
        return Err(INVALID.into());
    }
    let (key, error) = match purpose {
        Purpose::Play => ("streaming", "Прослушивание трека недоступно на Zaycev.net"),
        Purpose::Download => ("download", "Zaycev.net не разрешает скачивание трека"),
    };
    let token = entry[key].as_str().ok_or(error)?;
    if !(1..=128).contains(&token.len()) || !token.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(INVALID.into());
    }
    Ok(token)
}

fn handoff(site: &Site, raw: &str, id: u64) -> Result<Url, String> {
    let url = public_url(raw)?;
    let token = url
        .path()
        .strip_prefix(&format!("/track_auth/{id}/"))
        .ok_or(INVALID)?;
    if !site.owns(&url, "dl.")
        || token.is_empty()
        || !token
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
    {
        return Err(INVALID.into());
    }
    Ok(url)
}

fn media(raw: &str, id: u64) -> Result<String, String> {
    let url = public_url(raw)?;
    let (signature, path) = url.path()[1..].split_once('/').ok_or(INVALID)?;
    if url.domain() != Some("zaycev.cdn.zerocdn.com")
        || signature.is_empty()
        || path != format!("track/{id}.mp3")
    {
        return Err(INVALID.into());
    }
    Ok(url.into())
}

#[cfg(test)]
#[path = "../../../../tests/plugins/providers/zaycev/audio.rs"]
mod tests;
