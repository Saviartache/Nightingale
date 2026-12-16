use crate::{Services, Track};
use reqwest::{Response, StatusCode, Url};
use std::time::Duration;

#[cfg(test)]
#[path = "../tests/artwork/mod.rs"]
mod tests;

const MAX_BYTES: usize = 3 * 1024 * 1024;

fn trusted(services: &Services, provider: &str, raw: &str) -> Option<Url> {
    let url = services.providers.artwork_url(provider, raw)?;
    // Signed URLs and fragments must never become UI cache keys.
    (url.scheme() == "https" && url.query().is_none() && url.fragment().is_none()).then_some(url)
}

pub(super) fn reference(services: &Services, item: &Track) -> Option<String> {
    if let Some(path) = item.artwork.as_deref()
        && let Some(file) = path.strip_prefix("artwork/")
    {
        if file.contains('/') || file.chars().any(char::is_control) {
            return None;
        }
        let local = services.storage.resolve(path).ok()?;
        return local.into_os_string().into_string().ok();
    }
    let provider = services.providers.find(&item.provider)?;
    let id = provider.id();
    let url = provider
        .cover_url(&item.source_id, false)
        .and_then(|raw| trusted(services, id, &raw))
        .or_else(|| trusted(services, id, item.artwork.as_deref()?))?;
    Some(format!("{id}\n{url}"))
}

pub(super) async fn fetch(services: &Services, provider: &str, raw: &str) -> Option<Vec<u8>> {
    let url = trusted(services, provider, raw)?;
    // The shared client enforces public DNS results and disables redirects.
    let response = services
        .client
        .get(url)
        .timeout(Duration::from_secs(8))
        .send()
        .await
        .ok()?;
    read(response).await
}

async fn read(mut response: Response) -> Option<Vec<u8>> {
    let length = response.content_length().unwrap_or_default();
    if response.status() != StatusCode::OK || length > MAX_BYTES as u64 {
        return None;
    }
    let mut bytes = Vec::with_capacity(length as usize);
    while let Some(chunk) = response.chunk().await.ok()? {
        if chunk.len() > MAX_BYTES - bytes.len() {
            return None;
        }
        bytes.extend_from_slice(&chunk);
    }
    let image = bytes.starts_with(b"\xff\xd8\xff")
        || bytes.starts_with(b"\x89PNG\r\n\x1a\n")
        || bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP");
    image.then_some(bytes)
}
