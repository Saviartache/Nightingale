use super::Error;
use serde::Deserialize;

#[cfg(test)]
#[path = "../../tests/updater/release.rs"]
mod tests;

const MAX_BINARY: u64 = 256 * 1024 * 1024;
const DOWNLOADS: &str = "https://github.com/Saviartache/Nightingale/releases/download";

#[derive(Clone, Debug)]
pub(crate) struct Release {
    pub(crate) version: String,
    pub(super) url: String,
    pub(super) size: u64,
    pub(super) digest: [u8; 32],
}

#[derive(Deserialize)]
struct Metadata {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    state: String,
    size: u64,
    digest: Option<String>,
}

pub(super) fn binary(os: &str, arch: &str) -> Result<&'static str, Error> {
    match (os, arch) {
        ("windows", "x86_64") => Ok("Nightingale.exe"),
        ("linux", "x86_64") => Ok("Nightingale-linux-x64"),
        ("macos", "aarch64") => Ok("Nightingale-macos-arm64"),
        ("macos", "x86_64") => Ok("Nightingale-macos-x64"),
        _ => Err(Error::Unsupported),
    }
}

fn version(text: &str) -> Result<[u64; 3], Error> {
    let mut parts = text.split('.');
    let mut numbers = [0; 3];
    for number in &mut numbers {
        let part = parts.next().ok_or(Error::Metadata)?;
        if part.starts_with('+') || part.starts_with('0') && part.len() > 1 {
            return Err(Error::Metadata);
        }
        *number = part.parse().map_err(|_| Error::Metadata)?;
    }
    if parts.next().is_some() {
        return Err(Error::Metadata);
    }
    Ok(numbers)
}

fn checksum(digest: &str) -> Result<[u8; 32], Error> {
    let hex = digest
        .strip_prefix("sha256:")
        .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or(Error::Metadata)?;
    let mut bytes = [0; 32];
    for (i, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).map_err(|_| Error::Metadata)?;
    }
    Ok(bytes)
}

pub(super) fn parse(data: &[u8], current: &str, name: &str) -> Result<Option<Release>, Error> {
    let release: Metadata = serde_json::from_slice(data).map_err(|_| Error::Metadata)?;
    if release.draft || release.prerelease {
        return Ok(None);
    }
    let tag = release.tag_name;
    let next = tag.strip_prefix('v').ok_or(Error::Metadata)?;
    if version(next)? <= version(current)? {
        return Ok(None);
    }
    let mut matches = release.assets.iter().filter(|asset| asset.name == name);
    let asset = matches.next().ok_or(Error::Metadata)?;
    if matches.next().is_some()
        || asset.state != "uploaded"
        || !(1..=MAX_BINARY).contains(&asset.size)
    {
        return Err(Error::Metadata);
    }
    Ok(Some(Release {
        version: next.into(),
        url: format!("{DOWNLOADS}/{tag}/{name}"),
        size: asset.size,
        digest: checksum(asset.digest.as_deref().ok_or(Error::Metadata)?)?,
    }))
}
