use super::{DISK, release::Package};
use crate::{network, storage};
use reqwest::{Client, Response, StatusCode, Url, header};
use sha2::{Digest, Sha256};
use std::io::SeekFrom;
use std::time::Duration;
use tokio::io::{AsyncSeekExt, AsyncWriteExt};

const NETWORK: &str = "Не удалось загрузить FFmpeg. Проверьте подключение";
const INVALID: &str = "Недопустимый ответ сервера FFmpeg";
const MAX_ARCHIVE: u64 = 256 * 1024 * 1024;
const ASSET_PATH: &str = "/github-production-release-asset/292087234/";

async fn request(client: &Client, url: &str, seconds: u64) -> Result<Response, String> {
    let response = network::get(
        client
            .get(url)
            .header(header::ACCEPT_ENCODING, "identity")
            .timeout(Duration::from_secs(seconds)),
    )
    .await
    .map_err(|_| NETWORK)?;
    if response.headers().contains_key(header::CONTENT_ENCODING) {
        return Err(INVALID.into());
    }
    Ok(response)
}

pub(super) async fn metadata(client: &Client, url: &str) -> Result<String, String> {
    let mut response = request(client, url, 15).await?;
    if response.status() != StatusCode::OK {
        return Err(format!("Метаданные FFmpeg · HTTP {}", response.status()));
    }
    let mut data = Vec::new();
    while let Some(bytes) = response.chunk().await.map_err(|_| NETWORK)? {
        if data.len() + bytes.len() > 512 * 1024 {
            return Err(INVALID.into());
        }
        data.extend_from_slice(&bytes);
    }
    String::from_utf8(data).map_err(|_| INVALID.into())
}

pub(super) async fn redirect(client: &Client, url: &str) -> Result<String, String> {
    let response = request(client, url, 15).await?;
    if !response.status().is_redirection() {
        return Err(format!(
            "Перенаправление FFmpeg · HTTP {}",
            response.status()
        ));
    }
    response
        .headers()
        .get(header::LOCATION)
        .and_then(|value| value.to_str().ok())
        .filter(|value| value.len() <= 8192)
        .map(str::to_owned)
        .ok_or_else(|| INVALID.into())
}

pub(super) fn asset_url(location: &str) -> Result<Url, String> {
    let url = Url::parse(location).map_err(|_| INVALID)?;
    if url.scheme() != "https"
        || url.domain() != Some("release-assets.githubusercontent.com")
        || !url.path().starts_with(ASSET_PATH)
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
        || url.fragment().is_some()
    {
        return Err(INVALID.into());
    }
    Ok(url)
}

pub(super) async fn download(client: &Client, package: &Package) -> Result<std::fs::File, String> {
    let url = if package.url.starts_with("https://github.com/") {
        asset_url(&redirect(client, &package.url).await?)?.into()
    } else {
        package.url.clone()
    };
    let response = request(client, &url, 180).await?;
    receive(response, &package.digest).await
}

pub(super) async fn receive(mut response: Response, digest: &str) -> Result<std::fs::File, String> {
    if response.status() != StatusCode::OK {
        return Err(format!("Загрузка FFmpeg · HTTP {}", response.status()));
    }
    if response.content_length().is_some_and(|n| n > MAX_ARCHIVE) {
        return Err(INVALID.into());
    }
    let archive = tempfile::tempfile().map_err(|_| DISK)?;
    let mut archive = tokio::fs::File::from_std(archive);
    let mut remaining = MAX_ARCHIVE;
    let mut hash = Sha256::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| NETWORK)? {
        remaining = remaining.checked_sub(chunk.len() as u64).ok_or(INVALID)?;
        hash.update(&chunk);
        archive.write_all(&chunk).await.map_err(|_| DISK)?;
    }
    if storage::hex(&hash.finalize()) != digest {
        return Err("Контрольная сумма SHA-256 архива FFmpeg не совпадает".into());
    }
    archive.seek(SeekFrom::Start(0)).await.map_err(|_| DISK)?;
    Ok(archive.into_std().await)
}
