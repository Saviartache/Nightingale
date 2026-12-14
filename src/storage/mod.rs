mod config;
mod media;

use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

pub use config::Config;
pub(crate) use media::{MAX_BYTES, file_hash, media_digest, stream_hash};

pub const PROJECT_ID: &str = "k7m2x9a4";

pub(crate) fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8] = b"0123456789abcdef";
    let mut result = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        result.push(DIGITS[(byte >> 4) as usize] as char);
        result.push(DIGITS[(byte & 15) as usize] as char);
    }
    result
}

const DIRECTORIES: [&str; 9] = [
    "music",
    "artwork",
    "downloads",
    "providers",
    "filters",
    "cache",
    "backups",
    "logs",
    "temp",
];

#[derive(Clone, Debug)]
pub struct Storage {
    pub root: PathBuf,
}

impl Storage {
    pub fn open() -> Result<Self, String> {
        let docs = dirs::document_dir().ok_or("Не удалось определить каталог документов")?;
        Self::at(docs.join("Saviartache's Projects").join(PROJECT_ID))
    }

    pub fn at(root: PathBuf) -> Result<Self, String> {
        let storage = Self { root };
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        builder
            .create(&storage.root)
            .and_then(|_| reject_link(&storage.root))
            .map_err(|e| e.to_string())?;
        for dir in DIRECTORIES {
            builder
                .create(storage.resolve(dir)?)
                .map_err(|e| e.to_string())?;
        }
        let path = storage.resolve("config.json")?;
        if !path.try_exists().map_err(|e| e.to_string())? {
            storage.save_config(&Config::default())?;
        }
        Ok(storage)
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
        let dir = self.resolve("cache")?;
        let clear = || -> io::Result<()> {
            for entry in fs::read_dir(dir)? {
                let entry = entry?;
                if entry.file_type()?.is_dir() {
                    fs::remove_dir_all(entry.path())?;
                } else {
                    fs::remove_file(entry.path())?;
                }
            }
            Ok(())
        };
        clear().map_err(|e| e.to_string())
    }
}

fn reject_link(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_symlink() => Err(io::Error::other("Символическая ссылка в хранилище")),
        Err(e) if e.kind() != ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}
