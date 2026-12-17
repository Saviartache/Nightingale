mod metadata;

use std::fs::File;
use std::io::{self, Seek};
use std::path::{Path, PathBuf};

use tempfile::NamedTempFile;
use tokio::sync::Semaphore;

use crate::config::LOCAL_LIBRARY;
use crate::core::Track;
use crate::database::Database;
use crate::storage::{MAX_BYTES, Storage, file_hash, stream_hash};

#[cfg(test)]
#[path = "../../tests/library/mod.rs"]
pub(crate) mod tests;

type ImportResult<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

static IMPORT_SLOTS: Semaphore = Semaphore::const_new(2);

pub async fn import(storage: &Storage, db: &Database, path: PathBuf) -> Result<Track, String> {
    ingest(storage, db, move |storage| copy_audio(storage, &path)).await
}

pub async fn attach(
    storage: &Storage,
    db: &Database,
    mut track: Track,
    path: PathBuf,
) -> Result<Track, String> {
    if track.provider == LOCAL_LIBRARY
        || track.local_path.is_some()
        || db
            .get(track.id.clone())
            .await?
            .is_some_and(|t| t.local_path.is_some())
    {
        return Err("У трека уже есть локальная копия".into());
    }
    ingest(storage, db, move |storage| {
        let file = copy_audio(storage, &path)?;
        track.local_path = file.local_path;
        track.format = file.format;
        track.quality = file.quality;
        track.duration_ms = file.duration_ms;
        track.artwork = file.artwork.or(track.artwork);
        Ok(track)
    })
    .await
}

pub async fn register(
    storage: &Storage,
    db: &Database,
    mut track: Track,
    path: PathBuf,
) -> Result<Track, String> {
    ingest(storage, db, move |storage| {
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or("Недопустимое имя файла")?;
        let relative = format!("music/{name}");
        if storage.media_path(&relative)? != path || !path.is_file() {
            return Err("Файл вне медиатеки".into());
        }
        let mut file = File::open(path)?;
        metadata::populate(storage, &mut file, &mut track)?;
        track.local_path = Some(relative);
        Ok(track)
    })
    .await
}

async fn ingest(
    storage: &Storage,
    db: &Database,
    prepare: impl FnOnce(&Storage) -> ImportResult<Track> + Send + 'static,
) -> Result<Track, String> {
    let storage = storage.clone();
    let slot = IMPORT_SLOTS.acquire().await.map_err(|e| e.to_string())?;
    let track = tokio::task::spawn_blocking(move || {
        let _slot = slot;
        prepare(&storage).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())??;
    let id = track.id.clone();
    db.upsert(track).await?;
    db.get(id).await?.ok_or("Трек удалён при импорте".into())
}

fn copy_audio(storage: &Storage, path: &Path) -> ImportResult<Track> {
    let mut source = File::open(path)?;
    let info = source.metadata()?;
    if !info.is_file() || info.len() == 0 || info.len() > MAX_BYTES {
        return Err("Выберите непустой аудиофайл размером до 8 ГиБ".into());
    }
    let mut temp = NamedTempFile::new_in(&storage.root)?;
    let hash = stream_hash(&mut source, &mut temp)?;
    temp.rewind()?;
    let mut track = Track {
        id: format!("{LOCAL_LIBRARY}:{hash}"),
        source_id: hash.clone(),
        provider: LOCAL_LIBRARY.into(),
        ..Track::default()
    };
    metadata::populate(storage, temp.as_file_mut(), &mut track)?;
    if track.title.trim().is_empty() {
        track.title = path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| hash.clone());
    }
    let relative = format!("music/{hash}.{}", track.format);
    let target = storage.media_path(&relative)?;
    temp.as_file().sync_all()?;
    storage.ensure_dir("music")?;
    if let Err(e) = temp.persist_noclobber(&target) {
        if e.error.kind() != io::ErrorKind::AlreadyExists {
            return Err(e.error.into());
        }
        if file_hash(&target)? != hash {
            return Err("Нарушена целостность существующей копии".into());
        }
    }
    track.local_path = Some(relative);
    Ok(track)
}
