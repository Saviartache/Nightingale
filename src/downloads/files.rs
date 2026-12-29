use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use lofty::config::ParseOptions;
use lofty::file::FileType;
use lofty::probe::Probe;
use tokio::fs;

use super::{Context, Failure, Job, response::MAX_BYTES};
use crate::{core::Track, library, storage};

pub(super) async fn part_size(path: &Path) -> Result<u64, String> {
    match fs::metadata(path).await {
        Ok(file) if file.is_file() => Ok(file.len()),
        Ok(_) => Err("Ожидался обычный файл".into()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(0),
        Err(e) => Err(e.to_string()),
    }
}

pub(super) async fn remove_part(path: &Path) -> Result<(), String> {
    match fs::remove_file(path).await {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

pub(super) async fn existing(ctx: &Context, job: &Job) -> Result<Option<(Track, u64)>, String> {
    if let Some(track) = ctx.db.get(job.id().into()).await?
        && let Some(relative) = &track.local_path
    {
        let path = ctx.storage.media_path(relative)?;
        let size = part_size(&path).await?;
        if size > 0 {
            let digest = inspect(path, track.format.clone()).await?;
            if storage::media_digest(relative) != Some(digest.as_str())
                || job.spec.sha256.as_ref().is_some_and(|s| s != &digest)
            {
                return Err("Контрольная сумма локальной копии не совпадает".into());
            }
            return Ok(Some((track, size)));
        }
    }
    Ok(None)
}

pub(super) async fn publish(ctx: &Context, job: &mut Job) -> Result<(Track, u64), Failure> {
    let part = job.part(&ctx.storage)?;
    let track = job.spec.track.clone();
    let size = part_size(&part).await?;
    if size != 0 {
        // A damaged copy must be received again instead of being checked forever.
        let ready = job.ready.take();
        let digest = inspect(part.clone(), track.format.clone())
            .await
            .map_err(Failure::transient)?;
        if job.spec.sha256.as_ref().is_some_and(|s| s != &digest)
            || ready.is_some_and(|s| s != digest)
        {
            return Err(Failure::transient("Контрольная сумма SHA-256 не совпадает"));
        }
        // Recover a crash between the filesystem rename and the SQLite registration.
        job.ready = Some(digest);
        ctx.save([&*job]).await?;
    }
    let digest = job.ready.as_ref().ok_or("Загруженный файл отсутствует")?;
    if job.spec.sha256.as_ref().is_some_and(|s| s != digest) {
        return Err("Повреждена запись загрузки".into());
    }
    let path = ctx
        .storage
        .media_path(&format!("music/{digest}.{}", track.format))?;
    let previous = part_size(&path).await?;
    if previous > 0 {
        if inspect(path.clone(), track.format.clone()).await? != *digest {
            return Err("Повреждён существующий файл медиатеки".into());
        }
        remove_part(&part).await?;
    } else if size > 0 {
        ctx.storage.ensure_dir("music")?;
        fs::rename(&part, &path).await.map_err(|e| e.to_string())?;
    } else {
        job.ready = None;
        return Err(Failure::transient("Файл удалён. Возобновите загрузку."));
    }
    let track = library::register(&ctx.storage, &ctx.db, track, path).await?;
    Ok((track, previous.max(size)))
}

async fn inspect(path: PathBuf, format: String) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        if std::fs::metadata(&path).map_err(|e| e.to_string())?.len() > MAX_BYTES {
            return Err("Размер файла превышает 2 ГиБ".into());
        }
        let probe = Probe::open(&path)
            .map_err(|e| e.to_string())?
            .guess_file_type()
            .map_err(|e| e.to_string())?;
        if probe.file_type() != FileType::from_ext(format) {
            return Err("Аудиофайл не соответствует выбранному формату".into());
        }
        probe
            .options(ParseOptions::new().read_tags(false).read_cover_art(false))
            .read()
            .map_err(|_| "Не удалось проверить аудиофайл")?;
        storage::file_hash(&path)
    })
    .await
    .map_err(|_| "Ошибка проверки аудиофайла")?
}
