use super::{DISK, MAX_BINARY, Storage};
use crate::storage::{file_hash, stream_hash};
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{Read, Seek, Write};
use std::path::PathBuf;
use std::time::Duration;
use tempfile::NamedTempFile;

const NAME: &str = if cfg!(windows) {
    "ffmpeg.exe"
} else {
    "ffmpeg"
};

#[derive(Serialize, Deserialize)]
pub(super) struct Receipt {
    pub version: String,
    pub digest: String,
    size: u64,
    modified: std::time::SystemTime,
}

#[derive(Clone)]
pub(super) struct Files {
    storage: Storage,
    receipt: PathBuf,
}

impl Files {
    pub(super) fn new(storage: Storage, cache: PathBuf) -> Result<Self, String> {
        // Never trust a checksum copied into Documents together with the executable.
        let receipt = Storage { root: cache }.resolve("Nightingale/ffmpeg.json")?;
        Ok(Self { storage, receipt })
    }

    pub(super) fn bin(&self) -> Result<PathBuf, String> {
        self.storage.resolve("bin")
    }

    pub(super) fn path(&self) -> Result<PathBuf, String> {
        self.storage.resolve(&format!("bin/{NAME}"))
    }

    pub(super) fn candidate(&self) -> Option<Receipt> {
        let mut bytes = Vec::new();
        File::open(&self.receipt)
            .ok()?
            .take(1025)
            .read_to_end(&mut bytes)
            .ok()?;
        if bytes.len() > 1024 {
            return None;
        }
        let receipt: Receipt = serde_json::from_slice(&bytes).ok()?;
        let path = self.path().ok()?;
        let meta = fs::symlink_metadata(&path).ok()?;
        if !meta.is_file()
            || !(1..=MAX_BINARY).contains(&meta.len())
            || receipt.size != meta.len()
            || receipt.modified != meta.modified().ok()?
        {
            return None;
        }
        Some(receipt)
    }

    pub(super) fn cached(&self) -> Option<Receipt> {
        let receipt = self.candidate()?;
        (file_hash(&self.path().ok()?).ok()? == receipt.digest).then_some(receipt)
    }

    pub(super) fn fresh(&self) -> bool {
        fs::metadata(&self.receipt)
            .and_then(|meta| meta.modified())
            .ok()
            .and_then(|date| date.elapsed().ok())
            .is_some_and(|age| age < Duration::from_secs(86_400))
    }

    pub(super) fn record(&self, version: &str, digest: &str) -> Result<(), String> {
        let meta = fs::symlink_metadata(self.path()?).map_err(|_| DISK)?;
        let receipt = Receipt {
            version: version.into(),
            digest: digest.into(),
            size: meta.len(),
            modified: meta.modified().map_err(|_| DISK)?,
        };
        let parent = self.receipt.parent().ok_or(DISK)?;
        create_private_dir(parent)?;
        let mut file = NamedTempFile::new_in(parent).map_err(|_| DISK)?;
        let bytes = serde_json::to_vec(&receipt).map_err(|_| DISK)?;
        file.write_all(&bytes).map_err(|_| DISK)?;
        file.as_file().sync_all().map_err(|_| DISK)?;
        file.persist(&self.receipt).map_err(|_| DISK)?;
        Ok(())
    }

    pub(super) fn publish(
        &self,
        mut executable: NamedTempFile,
        version: &str,
    ) -> Result<(), String> {
        let path = self.path()?;
        executable.as_file().sync_all().map_err(|_| DISK)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            executable
                .as_file()
                .set_permissions(fs::Permissions::from_mode(0o700))
                .map_err(|_| DISK)?;
        }
        executable.rewind().map_err(|_| DISK)?;
        let digest =
            stream_hash(executable.as_file_mut(), &mut std::io::sink()).map_err(|_| DISK)?;
        executable.persist(&path).map_err(|_| DISK)?;
        self.record(version, &digest)
    }
}

pub(super) fn create_private_dir(path: &std::path::Path) -> Result<(), String> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(path).map_err(|_| DISK.into())
}
