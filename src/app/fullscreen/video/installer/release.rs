use super::http;
use reqwest::Client;
use serde::Deserialize;
use std::env::consts::{ARCH, OS};

const OFFICIAL: &str = "https://ffmpeg.org/download.html";
const MAC: &str = "https://ffmpeg.martin-riedl.de";
const BUILDS: &str = "https://api.github.com/repositories/292087234/releases/latest";
const ASSETS: &str = "https://github.com/FFmpeg-Builds/FFmpeg-Builds/releases/download/latest";
const MISSING: &str = "Для этой платформы ещё нет проверенной сборки FFmpeg";

pub(super) struct Package {
    pub url: String,
    pub digest: String,
    pub member: String,
}

pub(super) async fn latest(client: &Client) -> Result<String, String> {
    let page = http::metadata(client, OFFICIAL).await?;
    stable(&page).map(str::to_owned)
}

pub(super) fn stable(page: &str) -> Result<&str, String> {
    let version = page
        .split_once("https://ffmpeg.org/releases/ffmpeg-")
        .and_then(|(_, tail)| tail.split_once(".tar.xz"))
        .map(|(version, _)| version)
        .ok_or(MISSING)?;
    if !(2..=3).contains(&version.split('.').count())
        || !version.split('.').all(|part| {
            (1..=3).contains(&part.len()) && part.bytes().all(|byte| byte.is_ascii_digit())
        })
    {
        return Err(MISSING.into());
    }
    Ok(version)
}

pub(super) async fn package(client: &Client, version: &str) -> Result<Package, String> {
    let platform = match (OS, ARCH) {
        ("macos", "aarch64") => return mac(client, version, "arm64").await,
        ("macos", "x86_64") => return mac(client, version, "amd64").await,
        ("linux", "x86_64") => "linux64",
        ("linux", "aarch64") => "linuxarm64",
        ("windows", "x86_64") => "win64",
        ("windows", "aarch64") => "winarm64",
        _ => return Err(MISSING.into()),
    };
    github(&http::metadata(client, BUILDS).await?, version, platform)
}

fn digest(value: &str) -> Result<String, String> {
    if value.len() != 64 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(MISSING.into());
    }
    Ok(value.to_ascii_lowercase())
}

#[derive(Deserialize)]
struct Builds {
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    digest: Option<String>,
}

pub(super) fn github(data: &str, version: &str, platform: &str) -> Result<Package, String> {
    let branch = version.split('.').take(2).collect::<Vec<_>>().join(".");
    let directory = format!("ffmpeg-n{branch}-latest-{platform}-lgpl-{branch}");
    let (extension, binary) = if platform.starts_with("win") {
        ("zip", "ffmpeg.exe")
    } else {
        ("tar.xz", "ffmpeg")
    };
    let name = format!("{directory}.{extension}");
    let builds: Builds = serde_json::from_str(data).map_err(|_| MISSING)?;
    let checksum = builds
        .assets
        .into_iter()
        .find(|asset| asset.name == name)
        .and_then(|asset| asset.digest)
        .ok_or(MISSING)?;
    Ok(Package {
        url: format!("{ASSETS}/{name}"),
        digest: digest(checksum.strip_prefix("sha256:").ok_or(MISSING)?)?,
        member: format!("{directory}/bin/{binary}"),
    })
}

async fn mac(client: &Client, version: &str, cpu: &str) -> Result<Package, String> {
    let latest = format!("{MAC}/redirect/latest/macos/{cpu}/release/ffmpeg.zip");
    let path = http::redirect(client, &latest).await?;
    let url = mac_path(&path, cpu, version)?;
    let checksum = http::metadata(client, &format!("{url}.sha256")).await?;
    Ok(Package {
        url,
        digest: digest(checksum.split_whitespace().next().ok_or(MISSING)?)?,
        member: "ffmpeg".into(),
    })
}

pub(super) fn mac_path(path: &str, cpu: &str, version: &str) -> Result<String, String> {
    let timestamp = path
        .strip_prefix(&format!("/download/macos/{cpu}/"))
        .and_then(|tail| tail.strip_suffix(&format!("_{version}/ffmpeg.zip")))
        .ok_or(MISSING)?;
    if timestamp.len() != 10 || !timestamp.bytes().all(|b| b.is_ascii_digit()) {
        return Err(MISSING.into());
    }
    Ok(format!("{MAC}{path}"))
}
