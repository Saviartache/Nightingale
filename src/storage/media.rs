use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use super::{Storage, hex};

pub(crate) const MAX_BYTES: u64 = 8 * 1024 * 1024 * 1024;

pub(crate) fn media_digest(relative: &str) -> Option<&str> {
    let (directory, name) = relative.split_once('/')?;
    let (digest, extension) = name.split_once('.')?;
    if digest.len() != 64
        || !digest
            .bytes()
            .all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'))
    {
        return None;
    }
    match (directory, extension) {
        ("music", format) if crate::core::supports_format(format) => Some(digest),
        ("artwork", "png" | "jpg" | "webp") => Some(digest),
        _ => None,
    }
}

impl crate::core::engine::LocalMedia for Storage {
    fn open_audio(&self, path: &str) -> Result<File, String> {
        if !path.starts_with("music/") {
            return Err("Недопустимый аудиоисточник".into());
        }
        let path = self.media_path(path)?;
        if !path.is_file() {
            return Err("Файл отсутствует в медиатеке".into());
        }
        File::open(path).map_err(|_| "Не удалось открыть аудиофайл".into())
    }
}

impl Storage {
    pub(crate) fn media_path(&self, relative: &str) -> Result<PathBuf, String> {
        media_digest(relative).ok_or("Недопустимый путь к медиафайлу")?;
        self.resolve(relative)
    }
}

pub(crate) fn file_hash(path: &Path) -> Result<String, String> {
    let mut file = File::open(path).map_err(|e| e.to_string())?;
    stream_hash(&mut file, &mut io::sink()).map_err(|e| e.to_string())
}

pub(crate) fn stream_hash(file: &mut File, output: &mut impl Write) -> io::Result<String> {
    let mut hash = Sha256::new();
    let mut buffer = vec![0; 128 * 1024];
    let mut total = 0;
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            return Ok(hex(&hash.finalize()));
        }
        total += n as u64;
        if total > MAX_BYTES {
            return Err(io::Error::other("Размер файла превысил 8 ГиБ"));
        }
        hash.update(&buffer[..n]);
        output.write_all(&buffer[..n])?;
    }
}
