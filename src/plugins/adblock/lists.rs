use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use adblock::Engine;
use adblock::lists::{FilterSet, ParseOptions, RuleTypes};
use reqwest::{Client, header};
use tempfile::NamedTempFile;
use tokio::task::spawn_blocking;

use crate::{network::gzip, storage::Storage};

#[cfg(test)]
#[path = "../../../tests/plugins/adblock/lists.rs"]
mod tests;

const EXPIRES: Duration = Duration::from_secs(4 * 86_400);
const MAX_BYTES: usize = 12 * 1024 * 1024;
const INVALID: &str = "Некорректный список фильтрации";
const UNAVAILABLE: &str = "Не удалось обновить списки EasyList и EasyPrivacy";

pub(super) async fn cached(storage: &Storage) -> Result<Option<(Engine, bool)>, String> {
    let (ads, privacy) = tokio::join!(
        read_cache(storage.resolve("filters/easylist.txt")?),
        read_cache(storage.resolve("filters/easyprivacy.txt")?)
    );
    let (Some((a, x)), Some((b, y))) = (ads?, privacy?) else {
        return Ok(None);
    };
    Ok(Some((compile(vec![a, b]).await?, x || y)))
}

pub(super) async fn load(
    storage: &Storage,
    client: &Client,
    force: bool,
) -> Result<(Engine, bool), String> {
    let (ads, privacy) = tokio::join!(
        list(storage, client, "easylist", force),
        list(storage, client, "easyprivacy", force)
    );
    let (lists, stale) = match (ads, privacy) {
        (Ok((a, x)), Ok((b, y))) => (vec![a, b], x || y),
        (Ok((list, _)), Err(_)) | (Err(_), Ok((list, _))) => (vec![list], true),
        (Err(e), Err(_)) => return Err(e),
    };
    Ok((compile(lists).await?, stale))
}

async fn compile(lists: Vec<String>) -> Result<Engine, String> {
    spawn_blocking(move || network_rules(lists))
        .await
        .map_err(|_| INVALID.into())
}

fn network_rules(lists: Vec<String>) -> Engine {
    let mut set = FilterSet::new(false);
    for text in lists {
        set.add_filter_list(
            text,
            ParseOptions {
                rule_types: RuleTypes::NetworkOnly,
                ..ParseOptions::default()
            },
        );
    }
    Engine::new_with_filter_set(set)
}

async fn list(
    storage: &Storage,
    client: &Client,
    name: &str,
    force: bool,
) -> Result<(String, bool), String> {
    let path = storage.resolve(&format!("filters/{name}.txt"))?;
    let previous = read_cache(path.clone()).await?;
    if !force && let Some((text, false)) = previous {
        return Ok((text, false));
    }
    let text = match download(client, name).await {
        Ok(text) => text,
        Err(error) => return previous.map(|(list, _)| (list, true)).ok_or(error),
    };
    spawn_blocking(move || {
        save(&path, text.as_bytes()).map_err(|e| e.to_string())?;
        Ok((text, false))
    })
    .await
    .map_err(|_| UNAVAILABLE)?
}

async fn read_cache(path: PathBuf) -> Result<Option<(String, bool)>, String> {
    spawn_blocking(move || {
        let file = match std::fs::File::open(path) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error.to_string()),
        };
        let age = file
            .metadata()
            .and_then(|m| m.modified())
            .map_err(|e| e.to_string())?;
        let stale = !age.elapsed().is_ok_and(|age| age < EXPIRES);
        let mut bytes = Vec::new();
        file.take(MAX_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        Ok(valid_list(bytes).ok().map(|text| (text, stale)))
    })
    .await
    .map_err(|_| UNAVAILABLE)?
}

async fn download(client: &Client, name: &str) -> Result<String, String> {
    let primary = format!("https://easylist.to/easylist/{name}.txt");
    if let Ok(text) = fetch(client, primary, Duration::from_secs(8)).await {
        return Ok(text);
    }
    // Never append to an interrupted list. The mirror may serve another revision.
    let mirror = format!("https://easylist-downloads.adblockplus.org/{name}.txt");
    fetch(client, mirror, Duration::from_secs(17)).await
}

async fn fetch(client: &Client, url: String, timeout: Duration) -> Result<String, String> {
    let mut response = client
        .get(&url)
        .header(header::ACCEPT_ENCODING, "gzip")
        .timeout(timeout)
        .send()
        .await
        .map_err(|error| format!("{UNAVAILABLE} · {}", error.without_url()))?;
    if response.status() != reqwest::StatusCode::OK || response.url().as_str() != url {
        return Err(format!("{UNAVAILABLE} · HTTP {}", response.status()));
    }
    let compressed = gzip::encoded(response.headers())?;
    let length = response.content_length().unwrap_or_default();
    if length > MAX_BYTES as u64 {
        return Err(INVALID.into());
    }
    let mut bytes = Vec::with_capacity(length as usize);
    while let Some(chunk) = response.chunk().await.map_err(|error| {
        format!(
            "{UNAVAILABLE} · {} байт · {}",
            bytes.len(),
            error.without_url()
        )
    })? {
        if chunk.len() > MAX_BYTES - bytes.len() {
            return Err(INVALID.into());
        }
        bytes.extend_from_slice(&chunk);
    }
    spawn_blocking(move || {
        let bytes = if compressed {
            gzip::decode(bytes, MAX_BYTES)?
        } else {
            bytes
        };
        valid_list(bytes)
    })
    .await
    .map_err(|_| INVALID)?
}

fn valid_list(bytes: Vec<u8>) -> Result<String, String> {
    if !(1024..=MAX_BYTES).contains(&bytes.len()) || !bytes.starts_with(b"[Adblock Plus ") {
        return Err(INVALID.into());
    }
    String::from_utf8(bytes).map_err(|_| INVALID.into())
}

fn save(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let dir = path
        .parent()
        .ok_or_else(|| std::io::Error::other(INVALID))?;
    crate::storage::create_private_dir(dir)?;
    let mut temp = NamedTempFile::new_in(dir)?;
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;
    temp.persist(path)?;
    Ok(())
}
