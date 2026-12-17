use super::{Error, archive, release};
use rustix::fs::{CWD, RenameFlags, renameat_with};
use std::fs::{self, File, Permissions};
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use tempfile::{NamedTempFile, TempDir};

#[cfg(test)]
#[path = "../../tests/updater/bundle.rs"]
mod tests;

pub(super) const EXECUTABLE: &str = "Nightingale.app/Contents/MacOS/Nightingale";

pub(super) fn root(binary: &Path) -> Option<&Path> {
    let app = binary.parent()?.parent()?.parent()?;
    (binary.ends_with("Contents/MacOS/Nightingale") && app.extension()? == "app").then_some(app)
}

pub(super) struct Bundle {
    current: PathBuf,
    stage: TempDir,
}

impl Bundle {
    pub(super) fn prepare(current: &Path, zip: &NamedTempFile) -> Result<Self, Error> {
        let stage = tempfile::Builder::new()
            .prefix(".nightingale-")
            .tempdir_in(current.parent().ok_or(Error::Write)?)?;
        // Only materialise known files. Never trust paths or permissions from the ZIP.
        for (member, limit) in [
            (EXECUTABLE, release::MAX_BINARY),
            ("Nightingale.app/Contents/Info.plist", 64 * 1024),
            (
                "Nightingale.app/Contents/Resources/nightingale.icns",
                4 << 20,
            ),
            (
                "Nightingale.app/Contents/Resources/FONT-LICENSE.md",
                64 << 10,
            ),
            (
                "Nightingale.app/Contents/_CodeSignature/CodeResources",
                1 << 20,
            ),
        ] {
            let path = stage.path().join(member);
            fs::create_dir_all(path.parent().ok_or(Error::Write)?)?;
            let mut output = File::create_new(path)?;
            archive::extract(zip, member, &mut output, limit)?;
            if member == EXECUTABLE {
                output.set_permissions(Permissions::from_mode(0o755))?;
            }
            output.sync_all()?;
        }
        let bundle = Self {
            current: current.to_owned(),
            stage,
        };
        verify(&bundle.staged())?;
        Ok(bundle)
    }

    fn staged(&self) -> PathBuf {
        self.stage.path().join("Nightingale.app")
    }

    fn swap(&self) -> io::Result<()> {
        renameat_with(
            CWD,
            &self.current,
            CWD,
            self.staged(),
            RenameFlags::EXCHANGE,
        )?;
        Ok(())
    }

    pub(super) fn install<T>(self, launch: impl FnOnce() -> io::Result<T>) -> Result<T, Error> {
        verify(&self.current)?;
        self.swap()?;
        match launch() {
            Ok(child) => Ok(child),
            Err(_) if self.swap().is_ok() => Err(Error::Restart),
            Err(_) => {
                // The old application is still in the staging directory.
                let _ = self.stage.keep();
                Err(Error::Rollback)
            }
        }
    }
}

fn verify(app: &Path) -> Result<(), Error> {
    let status = Command::new("/usr/bin/codesign")
        .args([
            "--verify",
            "--strict",
            "-R",
            r#"=identifier "io.github.saviartache.nightingale""#,
        ])
        .arg(app)
        .status()?;
    if !status.success() {
        return Err(Error::Integrity);
    }
    Ok(())
}
