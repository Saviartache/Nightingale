use crate::Services;
use nightingale::core::Track;
use nightingale::downloads::{Download, Progress, Status};
use serde_json::json;
use tokio::fs;

pub(super) fn download(s: &Services, track: Track) -> Result<Download, String> {
    let provider = s.providers.get(&track.provider)?;
    let caps = provider.capabilities();
    if !caps.download || track.local_path.is_some() {
        return Err("Для этого трека загрузка недоступна".into());
    }
    if caps.file_links {
        let url = track.source_id.clone();
        return Download::new(track, &url);
    }
    if !caps.temporary_urls {
        return Err("Сервис не поддерживает автоматическую загрузку".into());
    }
    // Let the worker resolve and pin the first permitted variant, never a signed URL.
    let mut saved = provider.bookmark(&track);
    saved.format.clear();
    saved.quality.clear();
    saved.artwork = None;
    Download::temporary(saved)
}

pub(super) async fn progress(s: &Services, item: Progress) {
    let state = match item.status {
        Status::Queued | Status::Retrying(..) => "queued",
        Status::Running => "running",
        Status::Paused => "paused",
        Status::Failed(error) => {
            s.notice(error).await;
            "failed"
        }
        Status::Complete => "removed",
    };
    s.emit(json!({
        "type":"transfer", "state":state, "id":item.id, "title":item.title,
        "bytes":item.downloaded, "total":item.total.unwrap_or_default(),
    }))
    .await;
}

fn valid_dir(token: &str) -> bool {
    token.len() == 36
        && token.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
}

pub(super) async fn import(s: Services, relative: String) -> Result<Track, String> {
    let invalid = "Некорректный путь для импорта";
    let (dir, name) = relative.split_once('/').ok_or(invalid)?;
    if !valid_dir(dir) || name.contains('/') || name.chars().any(char::is_control) {
        return Err(invalid.into());
    }
    let source = s.storage.resolve(&format!("temp/{relative}"))?;
    let folder = source.parent().ok_or(invalid)?;
    let result = nightingale::library::import(&s.storage, &s.db, source.clone()).await;
    // The SAF copy is exclusively owned by this import, even when decoding fails.
    fs::remove_file(&source)
        .await
        .map_err(|_| "Не удалось очистить временный файл")?;
    fs::remove_dir(folder)
        .await
        .map_err(|_| "Не удалось очистить каталог импорта")?;
    result
}
