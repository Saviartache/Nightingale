use super::{Error, Prepared, Release, release};
use crate::network;
use reqwest::{Client, Response, StatusCode, Url, header};
use sha2::{Digest, Sha256};
use std::env::consts::{ARCH, OS};
use std::path::PathBuf;
use std::time::Duration;
use tokio::io::{AsyncWrite, AsyncWriteExt, BufWriter};

#[cfg(test)]
#[path = "../../tests/updater/download.rs"]
mod tests;

const LATEST: &str = "https://api.github.com/repos/Saviartache/Nightingale/releases/latest";
const METADATA_LIMIT: usize = 1024 * 1024;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);

pub(crate) async fn check() -> Result<Option<Release>, Error> {
    let name = release::package(OS, ARCH)?;
    let data = latest(&network::update_client()?).await?;
    release::parse(&data, env!("CARGO_PKG_VERSION"), name)
}

async fn latest(client: &Client) -> Result<Vec<u8>, Error> {
    let request = client
        .get(LATEST)
        .header(header::ACCEPT, "application/vnd.github+json")
        .timeout(REQUEST_TIMEOUT);
    let mut response = network::get(request).await?;
    if response.status() != StatusCode::OK {
        return Err(Error::Network);
    }
    let mut data = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        if chunk.len() > METADATA_LIMIT - data.len() {
            return Err(Error::Metadata);
        }
        data.extend_from_slice(&chunk);
    }
    Ok(data)
}

fn asset_redirect(location: &str) -> Result<Url, Error> {
    let url = Url::parse(location).map_err(|_| Error::Metadata)?;
    if url.scheme() != "https"
        || url.domain() != Some("release-assets.githubusercontent.com")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
        || url.fragment().is_some()
    {
        return Err(Error::Metadata);
    }
    Ok(url)
}

async fn fetch(client: &Client, url: &str) -> Result<Response, Error> {
    let timeout = Duration::from_secs(300);
    let mut response = network::get(client.get(url).timeout(timeout)).await?;
    // The client never follows redirects. Only GitHub's signed asset URL is needed.
    if response.status() == StatusCode::FOUND {
        let location = response
            .headers()
            .get(header::LOCATION)
            .and_then(|value| value.to_str().ok())
            .ok_or(Error::Metadata)?;
        let url = asset_redirect(location)?;
        response = network::get(client.get(url).timeout(timeout)).await?;
    }
    if response.status() != StatusCode::OK {
        return Err(Error::Network);
    }
    Ok(response)
}

async fn verify(
    mut response: Response,
    release: &Release,
    output: &mut (impl AsyncWrite + Unpin),
) -> Result<(), Error> {
    if response.content_length().is_some_and(|n| n != release.size) {
        return Err(Error::Integrity);
    }
    let mut remaining = release.size;
    let mut hash = Sha256::new();
    while let Some(chunk) = response.chunk().await? {
        remaining = remaining
            .checked_sub(chunk.len() as u64)
            .ok_or(Error::Integrity)?;
        hash.update(&chunk);
        output.write_all(&chunk).await?;
    }
    if remaining != 0 || <[u8; 32]>::from(hash.finalize()) != release.digest {
        return Err(Error::Integrity);
    }
    output.flush().await?;
    Ok(())
}

pub(crate) async fn download(release: Release) -> Result<Prepared, Error> {
    let client = network::update_client()?;
    let prepared = stage(&client, &release, std::env::current_exe()?).await?;
    #[cfg(unix)]
    let prepared = tokio::task::spawn_blocking(move || prepared.unpack())
        .await
        .map_err(|_| Error::Write)??;
    Ok(prepared)
}

async fn stage(client: &Client, release: &Release, target: PathBuf) -> Result<Prepared, Error> {
    let version = release.version.clone();
    let (prepared, file) = tokio::task::spawn_blocking(move || Prepared::create(target, version))
        .await
        .map_err(|_| Error::Write)??;
    let response = fetch(client, &release.url).await?;
    let file = tokio::fs::File::from_std(file);
    let mut output = BufWriter::with_capacity(256 * 1024, file);
    verify(response, release, &mut output).await?;
    output.into_inner().sync_all().await?;
    Ok(prepared)
}
