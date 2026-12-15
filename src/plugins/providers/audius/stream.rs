use super::{API, AudioSource, Client, INVALID, UNAVAILABLE, Url, valid_path};
use crate::config::network::{AUDIUS_CDN, audius_content};
use crate::core::PlaybackSource;
use crate::network;
use reqwest::header::LOCATION;
use std::time::Duration;

const BAD_LOCATION: &str = "Audius вернул неверный адрес потока";
const NODE: &str = "https://creatornode.audius.co/tracks/cidstream/";

async fn redirect(client: &Client, url: Url) -> Result<String, String> {
    let response = network::get(client.get(url).timeout(Duration::from_secs(8)))
        .await
        .map_err(|_| "Не удалось подключиться к Audius")?;
    if !response.status().is_redirection() {
        return Err(format!("{UNAVAILABLE} · HTTP {}", response.status()));
    }
    response
        .headers()
        .get(LOCATION)
        .and_then(|v| v.to_str().ok())
        .filter(|s| s.len() <= 8192)
        .map(str::to_owned)
        .ok_or_else(|| BAD_LOCATION.into())
}

pub(super) async fn resolve(client: &Client, path: &str) -> Result<String, String> {
    if !valid_path(path, false) {
        return Err(INVALID.into());
    }
    let mut url = Url::parse(&format!("{API}/resolve")).expect("static URL");
    url.query_pairs_mut()
        .append_pair("url", &format!("https://audius.co{path}"));
    let location = redirect(client, url).await?;
    location
        .strip_prefix("/v1/tracks/")
        .filter(|s| (3..=32).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric()))
        .map(str::to_owned)
        .ok_or_else(|| BAD_LOCATION.into())
}

pub(super) fn content_id(location: &str) -> Option<&str> {
    let (cid, query) = location.strip_prefix(NODE)?.split_once('?')?;
    (matches!(cid.len(), 46 | 62)
        && cid.bytes().all(|b| b.is_ascii_alphanumeric())
        && !query.is_empty()
        && !query.contains('#'))
    .then_some(cid)
}

pub(super) fn media_url(location: &str, cid: &str) -> Result<Url, String> {
    let url = network::stream_url(location)?;
    if url.domain() != Some(AUDIUS_CDN)
        || audius_content(url.path()) != Some(cid)
        || url.query().is_none()
    {
        return Err(BAD_LOCATION.into());
    }
    Ok(url)
}

pub(super) async fn sources(client: &Client, path: &str) -> Result<Vec<AudioSource>, String> {
    let key = resolve(client, path).await?;
    let endpoint = Url::parse(&format!("{API}/tracks/{key}/stream")).map_err(|_| INVALID)?;
    let node = redirect(client, endpoint).await?;
    let cid = content_id(&node).ok_or(BAD_LOCATION)?;
    let location = redirect(client, Url::parse(&node).map_err(|_| BAD_LOCATION)?).await?;
    let media = media_url(&location, cid)?;
    Ok(vec![AudioSource {
        playback: PlaybackSource::Direct("audius", media.into()),
        format: "mp3".into(),
        quality: String::new(),
        download: None,
    }])
}
