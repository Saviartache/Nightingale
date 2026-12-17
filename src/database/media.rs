use std::collections::HashSet;
use std::fs::{self, File};
use std::io::ErrorKind;
use std::path::Path;

use rusqlite::Connection;
use tempfile::NamedTempFile;

use super::DbResult;
use crate::storage::{Storage, create_private_dir, file_hash, media_digest, stream_hash};

const MEDIA_DIRS: [&str; 2] = ["music", "artwork"];

fn references(snapshot: &Connection) -> DbResult<HashSet<String>> {
    let mut statement = snapshot.prepare(
        "SELECT path, 'music/' FROM local_files
         UNION ALL SELECT artwork, 'artwork/' FROM tracks
         WHERE artwork IS NOT NULL AND substr(artwork, 1, 8) != 'https://'",
    )?;
    let mut rows = statement.query([])?;
    let mut files = HashSet::new();
    while let Some(row) = rows.next()? {
        let relative: String = row.get(0)?;
        if !relative.starts_with(&row.get::<_, String>(1)?) || media_digest(&relative).is_none() {
            return Err("Некорректный путь в резервной копии".into());
        }
        files.insert(relative);
    }
    Ok(files)
}

pub(super) fn archive(snapshot: &Connection, storage: &Storage) -> DbResult<HashSet<String>> {
    let files = references(snapshot)?;
    for relative in &files {
        let source = storage.media_path(relative)?;
        let target = storage.resolve(&format!("backups/{relative}"))?;
        if !target.try_exists()? {
            publish(&source, &target, relative)?;
        }
        if !target.is_file() || target.metadata()?.len() != source.metadata()?.len() {
            return Err("Повреждён файл резервной копии".into());
        }
    }
    Ok(files)
}

// Media files are immutable. Reuse their inode where the filesystem supports it.
fn publish(source: &Path, target: &Path, relative: &str) -> DbResult<()> {
    if !source.is_file() {
        return Err("Файл медиатеки отсутствует".into());
    }
    let dir = target.parent().ok_or("Недопустимый каталог")?;
    if !dir.is_dir() {
        create_private_dir(dir)?;
    }
    match fs::hard_link(source, target) {
        Ok(()) => return Ok(()),
        Err(e) if e.kind() == ErrorKind::AlreadyExists => return Err(e.into()),
        Err(_) => {}
    }
    let mut temp = NamedTempFile::new_in(dir)?;
    let digest = stream_hash(&mut File::open(source)?, &mut temp)?;
    if Some(digest.as_str()) != media_digest(relative) {
        return Err("Нарушена целостность медиафайла".into());
    }
    temp.as_file().sync_all()?;
    temp.persist_noclobber(target)?;
    Ok(())
}

pub(super) fn prune(storage: &Storage, keep: &HashSet<String>) -> DbResult<()> {
    for dir in MEDIA_DIRS {
        let backup = storage.resolve(&format!("backups/{dir}"))?;
        let entries = match fs::read_dir(backup) {
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            result => result?,
        };
        for item in entries {
            let item = item?;
            let relative = format!("{dir}/{}", item.file_name().to_string_lossy());
            if item.file_type()?.is_file()
                && media_digest(&relative).is_some()
                && !keep.contains(&relative)
            {
                fs::remove_file(item.path())?;
            }
        }
    }
    Ok(())
}

pub(super) fn restore(
    snapshot: &Connection,
    storage: &Storage,
    commit: impl FnOnce() -> DbResult<()>,
) -> DbResult<()> {
    let files = references(snapshot)?;
    let mut added = Vec::new();
    let restore = || -> DbResult<()> {
        for relative in files {
            let source = storage.resolve(&format!("backups/{relative}"))?;
            let target = storage.media_path(&relative)?;
            let expected = media_digest(&relative);
            if !source.is_file() || Some(file_hash(&source)?.as_str()) != expected {
                return Err("Повреждён медиафайл резервной копии".into());
            }
            if !target.try_exists()? {
                publish(&source, &target, &relative)?;
                added.push(target.clone());
            }
            if !target.is_file() || Some(file_hash(&target)?.as_str()) != expected {
                return Err("Контрольная сумма файла медиатеки не совпадает".into());
            }
        }
        commit()
    };
    if let Err(error) = restore() {
        for target in added {
            fs::remove_file(target)?;
        }
        return Err(error);
    }
    Ok(())
}
