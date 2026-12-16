mod auth;

#[cfg(test)]
#[path = "../../../../tests/plugins/providers/soundcloud/api.rs"]
mod tests;

use super::super::registry::parse_url;
use super::{INCOMPLETE, INVALID, UNAVAILABLE, web};
use crate::config::network::soundcloud_hls;
use crate::network;
use reqwest::header::{ACCEPT, AUTHORIZATION, HeaderValue, LOCATION};
use reqwest::{Client, Response, StatusCode, Url};
use serde::Deserialize;
use std::time::Duration;

const BAD_LOCATION: &str = "SoundCloud вернул неверный адрес аудиопотока";
const OFFLINE: &str = "Не удалось подключиться к SoundCloud";
pub(super) const BEST_RATE: u16 = 160;

pub(super) struct Api(Option<auth::Access>);

impl Api {
    pub(super) fn from_env() -> Self {
        Self(auth::Access::new(
            std::env::var("NIGHTINGALE_SOUNDCLOUD_ACCESS_TOKEN").ok(),
            std::env::var("NIGHTINGALE_SOUNDCLOUD_CLIENT_ID").ok(),
            std::env::var("NIGHTINGALE_SOUNDCLOUD_CLIENT_SECRET").ok(),
        ))
    }

    pub(super) fn configured(&self) -> bool {
        self.0.is_some()
    }

    pub(super) async fn streams(
        &self,
        client: &Client,
        track: u64,
    ) -> Result<Vec<(Url, u16)>, String> {
        if track == 0 {
            return Err(INVALID.into());
        }
        let access = self
            .0
            .as_ref()
            .ok_or("Не настроен доступ к API SoundCloud")?;
        let url = endpoint(track);
        let load = async {
            let mut auth = access.header(client, None).await?;
            let mut response = request_streams(client, &url, &auth).await?;
            if response.status() == StatusCode::UNAUTHORIZED {
                auth = access.header(client, Some(&auth)).await?;
                response = request_streams(client, &url, &auth).await?;
            }
            let body = web::body(response, "SoundCloud", 64 * 1024).await?;
            select(client, &url, &auth, &body).await
        };
        tokio::time::timeout(Duration::from_secs(20), load)
            .await
            .map_err(|_| "Истекло время ожидания SoundCloud")?
    }
}

fn endpoint(track: u64) -> Url {
    Url::parse(&format!(
        "https://api.soundcloud.com/tracks/soundcloud:tracks:{track}/streams"
    ))
    .expect("static origin and numeric track ID")
}

async fn request_streams(
    client: &Client,
    url: &Url,
    auth: &HeaderValue,
) -> Result<Response, String> {
    let request = client
        .get(url.clone())
        .header(ACCEPT, "application/json")
        .header(AUTHORIZATION, auth.clone());
    network::get(request).await.map_err(|_| OFFLINE.into())
}

#[derive(Deserialize)]
struct Streams {
    hls_aac_160_url: Option<String>,
    hls_aac_96_url: Option<String>,
}

async fn select(
    client: &Client,
    url: &Url,
    auth: &HeaderValue,
    body: &str,
) -> Result<Vec<(Url, u16)>, String> {
    let data: Streams = serde_json::from_str(body).map_err(|_| INCOMPLETE)?;
    let variants = [(data.hls_aac_160_url, BEST_RATE), (data.hls_aac_96_url, 96)];
    let requests = variants.into_iter().filter_map(|(raw, rate)| {
        let raw = raw?;
        Some(async move { resolve(client, url, auth, &raw).await.map(|u| (u, rate)) })
    });
    let mut list = Vec::with_capacity(2);
    let mut error = None;
    for result in futures::future::join_all(requests).await {
        match result {
            Ok(entry) => list.push(entry),
            Err(reason) => error = Some(reason),
        }
    }
    if list.is_empty() {
        return Err(error.unwrap_or_else(|| UNAVAILABLE.to_owned()));
    }
    Ok(list)
}

fn redirect_allowed(url: &Url, endpoint: &Url) -> bool {
    let Some(tail) = url
        .path()
        .strip_prefix(endpoint.path())
        .and_then(|s| s.strip_prefix('/'))
    else {
        return false;
    };
    let id = tail
        .strip_suffix("/hls")
        .or_else(|| tail.strip_suffix('/'))
        .unwrap_or(tail);
    url.domain() == endpoint.domain()
        && url.query().is_none()
        && url.fragment().is_none()
        && (1..=64).contains(&id.len())
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

pub(super) fn playlist(raw: &str) -> Result<Url, String> {
    parse_url(raw)
        .filter(|url| {
            url.fragment().is_none()
                && url.path().ends_with(".m3u8")
                && soundcloud_hls(url.host_str().unwrap_or_default(), url.path())
        })
        .ok_or_else(|| BAD_LOCATION.into())
}

async fn resolve(client: &Client, url: &Url, auth: &HeaderValue, raw: &str) -> Result<Url, String> {
    if !raw.starts_with("https://api.soundcloud.com/") {
        return playlist(raw);
    }
    let target = parse_url(raw)
        .filter(|target| redirect_allowed(target, url))
        .ok_or(BAD_LOCATION)?;
    // The authenticated API hop returns a signed CDN URL. Never forward the header.
    let request = client.head(target).header(AUTHORIZATION, auth.clone());
    let response = network::get(request).await.map_err(|_| OFFLINE)?;
    if !matches!(response.status().as_u16(), 301 | 302 | 303 | 307 | 308) {
        return Err(format!("{UNAVAILABLE} · HTTP {}", response.status()));
    }
    let location = response.headers().get(LOCATION).ok_or(BAD_LOCATION)?;
    playlist(location.to_str().map_err(|_| BAD_LOCATION)?)
}
