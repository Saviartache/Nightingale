use std::path::{Path, PathBuf};
use std::{fs, io};
use tempfile::TempPath;

#[cfg(test)]
#[path = "../../tests/updater/replace.rs"]
mod tests;

#[must_use]
pub(super) struct Installed {
    target: PathBuf,
    previous: PathBuf,
}

impl Installed {
    pub(super) fn rollback(self) -> io::Result<()> {
        fs::rename(self.previous, &self.target)?;
        #[cfg(windows)]
        fs::remove_dir(backup_dir(&self.target))?;
        Ok(())
    }

    pub(super) fn finish(self) {
        #[cfg(unix)]
        if fs::remove_file(self.previous).is_err() {
            eprintln!(r#"{{"event":"update_cleanup_failed"}}"#);
        }
        // The Windows image stays in use until this process exits.
        #[cfg(windows)]
        if fs::remove_file(self.previous).is_ok() {
            remove_backup_dir(&backup_dir(&self.target));
        }
    }
}

pub(super) fn install(target: &Path, fresh: TempPath) -> io::Result<Installed> {
    let metadata = target.symlink_metadata()?;
    if !metadata.is_file() || !fresh.symlink_metadata()?.is_file() {
        return Err(io::Error::from(io::ErrorKind::InvalidInput));
    }
    #[cfg(unix)]
    let previous = {
        use std::os::unix::fs::PermissionsExt;

        let mode = (metadata.permissions().mode() & 0o777) | 0o100;
        fs::set_permissions(&fresh, fs::Permissions::from_mode(mode))?;
        // Keep the old inode reachable without a gap in the executable path.
        let backup = fresh.with_added_extension("previous");
        fs::hard_link(target, &backup)?;
        if let Err(error) = fresh.persist(target) {
            fs::remove_file(backup)?;
            return Err(error.error);
        }
        backup
    };
    #[cfg(windows)]
    let previous = swap_windows(target, fresh)?;
    Ok(Installed {
        target: target.to_owned(),
        previous,
    })
}

#[cfg(any(windows, test))]
fn backup_dir(target: &Path) -> PathBuf {
    target.with_added_extension("nightingale-update")
}

#[cfg(any(windows, test))]
fn swap_windows(target: &Path, fresh: TempPath) -> io::Result<PathBuf> {
    let dir = backup_dir(target);
    fs::create_dir(&dir)?;
    let previous = dir.join("previous");
    if let Err(error) = fs::rename(target, &previous) {
        fs::remove_dir(dir)?;
        return Err(error);
    }
    if let Err(error) = fresh.persist_noclobber(target) {
        fs::rename(previous, target)?;
        fs::remove_dir(dir)?;
        return Err(error.error);
    }
    Ok(previous)
}

#[cfg(any(windows, test))]
pub(super) fn cleanup(target: &Path) {
    let dir = backup_dir(target);
    if !dir.symlink_metadata().is_ok_and(|meta| meta.is_dir()) {
        return;
    }
    let previous = dir.join("previous");
    for delay_ms in [0, 100, 250, 500, 1000, 2000] {
        std::thread::sleep(std::time::Duration::from_millis(delay_ms));
        match fs::remove_file(&previous) {
            Ok(()) => return remove_backup_dir(&dir),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return remove_backup_dir(&dir);
            }
            Err(_) => continue,
        }
    }
    eprintln!(r#"{{"event":"update_cleanup_failed"}}"#);
}

#[cfg(any(windows, test))]
fn remove_backup_dir(dir: &Path) {
    if fs::remove_dir(dir).is_err() {
        eprintln!(r#"{{"event":"update_cleanup_failed"}}"#);
    }
}
