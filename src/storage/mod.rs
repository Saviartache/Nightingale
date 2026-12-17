#[cfg(feature = "desktop")]
pub(crate) mod accounts;
mod config;
mod line_effects;
#[cfg(feature = "catalog")]
mod media;
#[cfg(feature = "desktop")]
pub(crate) mod theme;

#[cfg(test)]
#[path = "../../tests/storage/layout.rs"]
mod tests;

use std::fs;
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use tempfile::NamedTempFile;

#[cfg(feature = "desktop")]
pub use accounts::AccountGrant;
pub use config::{Config, PixelGrid};
pub use line_effects::{LineEffects, LineTuning};
#[cfg(feature = "catalog")]
pub(crate) use media::{MAX_BYTES, file_hash, media_digest, stream_hash};

pub const PROJECT_ID: &str = "k7m2x9a4";

pub(crate) fn projects_dir() -> Result<PathBuf, String> {
    let docs = dirs::document_dir();
    #[cfg(target_os = "linux")]
    let docs = docs.or_else(|| dirs::home_dir().map(|home| home.join("Documents")));
    let docs = docs.ok_or("Не удалось определить каталог документов")?;
    Ok(docs.join("Saviartache's Projects"))
}

pub(crate) fn write_json(path: &Path, value: &impl serde::Serialize) -> io::Result<()> {
    let dir = path
        .parent()
        .ok_or_else(|| io::Error::other("Нет каталога"))?;
    let mut file = NamedTempFile::new_in(dir)?;
    file.write_all(&serde_json::to_vec_pretty(value)?)?;
    file.as_file().sync_all()?;
    file.persist(path).map_err(|e| e.error)?;
    Ok(())
}

#[cfg(feature = "catalog")]
pub(crate) fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8] = b"0123456789abcdef";
    let mut result = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        result.push(DIGITS[(byte >> 4) as usize] as char);
        result.push(DIGITS[(byte & 15) as usize] as char);
    }
    result
}

#[derive(Clone, Debug)]
pub struct Storage {
    pub root: PathBuf,
}

impl Storage {
    pub fn open() -> Result<Self, String> {
        Self::at(projects_dir()?.join(PROJECT_ID))
    }

    pub fn at(root: PathBuf) -> Result<Self, String> {
        create_private_dir(&root).map_err(|e| e.to_string())?;
        let storage = Self { root };
        let path = storage.resolve("config.json")?;
        if path.try_exists().map_err(|e| e.to_string())? {
            if let Err(e) = storage.prune_empty_dirs() {
                eprintln!(
                    r#"{{"event":"storage_cleanup_failed","kind":"{:?}"}}"#,
                    e.kind()
                );
            }
        } else {
            storage.save_config(&Config::default())?;
        }
        Ok(storage)
    }

    fn prune_empty_dirs(&self) -> io::Result<()> {
        for entry in fs::read_dir(&self.root)? {
            let entry = entry?;
            let children: &[&str] = match entry.file_name().to_str() {
                Some("providers") => &["providers/youtube"],
                Some("backups") => &["backups/music", "backups/artwork"],
                Some("cache" | "logs" | "temp" | "downloads" | "music" | "artwork" | "filters") => {
                    &[]
                }
                _ => continue,
            };
            if !entry.file_type()?.is_dir() {
                continue;
            }
            for child in children {
                if let Ok(path) = self.resolve(child) {
                    remove_if_empty(&path)?;
                }
            }
            remove_if_empty(&entry.path())?;
        }
        Ok(())
    }

    #[cfg(feature = "catalog")]
    pub(crate) fn ensure_dir(&self, relative: &str) -> Result<PathBuf, String> {
        let path = self.resolve(relative)?;
        create_private_dir(&path).map_err(|e| e.to_string())?;
        Ok(path)
    }

    pub fn resolve(&self, relative: &str) -> Result<PathBuf, String> {
        let mut path = self.root.clone();
        for segment in relative.split('/') {
            if matches!(segment, "" | "." | "..")
                || segment.contains([':', '\\', '\0'])
                || segment.ends_with(['.', ' '])
            {
                return Err("Недопустимый относительный путь".into());
            }
            path.push(segment);
            reject_link(&path).map_err(|e| e.to_string())?;
        }
        Ok(path)
    }

    pub fn clear_cache(&self) -> Result<(), String> {
        match fs::remove_dir_all(self.resolve("cache")?) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error.to_string()),
        }
    }
}

// Never recurse or remove a file, even if a writer races cleanup.
fn remove_if_empty(path: &Path) -> io::Result<()> {
    fs::remove_dir(path).or_else(|error| match error.kind() {
        ErrorKind::NotFound | ErrorKind::DirectoryNotEmpty | ErrorKind::NotADirectory => Ok(()),
        _ => Err(error),
    })
}

pub(crate) fn create_private_dir(path: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(path)?;
    reject_link(path)
}

fn reject_link(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_symlink() => Err(io::Error::other("Символическая ссылка в хранилище")),
        Err(e) if e.kind() != ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}
