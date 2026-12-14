use super::{reject_link, write_json};
use std::fs::{self, File};
use std::io::{self, ErrorKind, Read};
use std::path::{Path, PathBuf};
use uikit::ThemeType;

#[cfg(test)]
#[path = "../../tests/storage/theme.rs"]
mod tests;

const LIMIT: u64 = 256;

fn shared_dir(projects: &Path) -> io::Result<PathBuf> {
    let shared = projects.join("Shared");
    reject_link(projects)?;
    reject_link(&shared)?;
    Ok(shared)
}

pub(crate) fn load(projects: &Path) -> io::Result<ThemeType> {
    let path = shared_dir(projects)?.join("theme.json");
    let metadata = match fs::symlink_metadata(&path) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(ThemeType::default()),
        other => other?,
    };
    if !metadata.is_file() {
        return Err(io::Error::other("Недопустимый файл темы"));
    }
    let mut data = Vec::new();
    File::open(path)?.take(LIMIT + 1).read_to_end(&mut data)?;
    if data.len() as u64 > LIMIT {
        return Ok(ThemeType::default());
    }
    Ok(serde_json::from_slice(&data).unwrap_or_default())
}

pub(crate) fn save(projects: &Path, theme: ThemeType) -> io::Result<()> {
    let dir = shared_dir(projects)?;
    fs::create_dir_all(&dir)?;
    let path = dir.join("theme.json");
    reject_link(&path)?;
    write_json(&path, &theme)
}
