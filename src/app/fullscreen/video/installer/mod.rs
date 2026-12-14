mod archive;
mod files;
mod http;
mod release;

use super::decoder;
use crate::storage::Storage;
use files::{Files, Receipt};
use reqwest::Client;
use std::path::PathBuf;
use std::time::Duration;
use tokio::task::spawn_blocking;
use tokio::time::timeout;

#[cfg(test)]
#[path = "../../../../../tests/app/ffmpeg.rs"]
mod tests;

const DISK: &str =
    "Не удалось сохранить FFmpeg. Проверьте доступ к папке программы и свободное место";
const MAX_BINARY: u64 = 384 * 1024 * 1024;
const TIMEOUT: &str = "Истекло время загрузки FFmpeg. Повторите попытку";

pub(super) struct Program {
    path: PathBuf,
    managed: Option<Files>,
}

impl Program {
    pub(super) async fn verified(self) -> Result<PathBuf, String> {
        if let Some(files) = self.managed {
            let checked = spawn_blocking(move || files.cached())
                .await
                .map_err(|_| DISK)?;
            checked.ok_or("Копия FFmpeg повреждена. Повторите загрузку видео")?;
        }
        Ok(self.path)
    }
}

pub(super) async fn resolve(
    storage: Storage,
    client: &Client,
    automatic: bool,
) -> Result<Program, String> {
    let root = storage.root.clone();
    let system = spawn_blocking(move || {
        let path = decoder::executable()?;
        if path.starts_with(&root) || path.canonicalize().is_ok_and(|path| path.starts_with(root)) {
            return Err("Для FFmpeg из папки приложения нужна проверка подлинности".into());
        }
        Ok(Program {
            path,
            managed: None,
        })
    })
    .await
    .map_err(|_| "Не удалось найти FFmpeg")?;
    if std::env::var_os("NIGHTINGALE_FFMPEG").is_some() {
        return system;
    }
    let files = Files::new(storage, dirs::cache_dir().ok_or(DISK)?)?;
    let cached = files.candidate();
    if cached.is_none() && !automatic {
        return system;
    }
    if automatic
        && (cached.is_none() || !files.fresh())
        && let Err(error) = refresh(&files, client, cached.as_ref()).await
        && cached.is_none()
    {
        return system.map_err(|_| error);
    }
    Ok(Program {
        path: files.path()?,
        managed: Some(files),
    })
}

async fn refresh(files: &Files, client: &Client, cached: Option<&Receipt>) -> Result<(), String> {
    let version = release::latest(client).await?;
    if let Some(previous) = cached.filter(|cached| cached.version == version) {
        return files.record(&version, &previous.digest);
    }
    let package = release::package(client, &version).await?;
    let dir = files.bin()?;
    files::create_private_dir(&dir)?;
    let archive = http::download(client, &package).await?;
    let unpack = archive::extract(archive, package.member, files.bin()?);
    let binary = timeout(Duration::from_secs(60), unpack)
        .await
        .map_err(|_| TIMEOUT)??;
    let files = files.clone();
    spawn_blocking(move || files.publish(binary, &version))
        .await
        .map_err(|_| DISK)?
}
