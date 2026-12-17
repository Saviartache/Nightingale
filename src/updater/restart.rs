use super::{Error, replace};
use std::fs::{File, TryLockError};
use std::io::{self, IsTerminal, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;
use tempfile::NamedTempFile;

#[cfg(test)]
#[path = "../../tests/updater/restart.rs"]
mod tests;

const RESTART: &str = "--after-update";

pub(crate) struct Prepared {
    target: PathBuf,
    original: File,
    fresh: NamedTempFile,
    version: String,
    #[cfg(target_os = "macos")]
    bundle: Option<super::bundle::Bundle>,
}

impl Prepared {
    pub(super) fn create(target: PathBuf, version: String) -> Result<(Self, File), Error> {
        let original = File::open(&target)?;
        original.try_lock().map_err(|error| match error {
            TryLockError::WouldBlock => Error::Busy,
            TryLockError::Error(_) => Error::Write,
        })?;
        #[cfg(target_os = "macos")]
        let destination = super::bundle::root(&target).unwrap_or(&target);
        #[cfg(not(target_os = "macos"))]
        let destination = &target;
        let fresh = temporary_file(destination)?;
        let file = fresh.as_file().try_clone()?;
        Ok((
            Self {
                target,
                original,
                fresh,
                version,
                #[cfg(target_os = "macos")]
                bundle: None,
            },
            file,
        ))
    }

    #[cfg(unix)]
    pub(super) fn unpack(mut self) -> Result<Self, Error> {
        #[cfg(target_os = "macos")]
        if let Some(app) = super::bundle::root(&self.target) {
            self.bundle = Some(super::bundle::Bundle::prepare(app, &self.fresh)?);
            return Ok(self);
        }
        #[cfg(target_os = "macos")]
        let member = super::bundle::EXECUTABLE;
        #[cfg(not(target_os = "macos"))]
        let member = "nightingale";
        let mut binary = temporary_file(&self.target)?;
        super::archive::extract(
            &self.fresh,
            member,
            binary.as_file_mut(),
            super::release::MAX_BINARY,
        )?;
        binary.as_file().sync_all()?;
        self.fresh = binary;
        Ok(self)
    }

    pub(crate) async fn restart(self) -> Result<Child, Error> {
        tokio::task::spawn_blocking(move || self.install())
            .await
            .map_err(|_| Error::Write)?
    }

    fn install(self) -> Result<Child, Error> {
        let previous = self.original.metadata()?;
        let current = self.target.metadata()?;
        if previous.len() != current.len() || previous.modified()? != current.modified()? {
            return Err(Error::Busy);
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if previous.dev() != current.dev() || previous.ino() != current.ino() {
                return Err(Error::Busy);
            }
        }
        #[cfg(target_os = "macos")]
        if let Some(bundle) = self.bundle {
            return bundle.install(|| launch(&self.target, self.version));
        }
        // Reopen checks the temporary inode on Unix. Reject non-binaries before
        // execvp can fall back to interpreting a malformed executable as shell input.
        let mut header = [0; 4];
        self.fresh
            .reopen()
            .and_then(|mut file| file.read_exact(&mut header))
            .map_err(|_| Error::Integrity)?;
        let native = match std::env::consts::OS {
            "macos" => matches!(
                header,
                [0xcf, 0xfa, 0xed, 0xfe] | [0xca, 0xfe, 0xba, 0xbe | 0xbf]
            ),
            "linux" => header == *b"\x7fELF",
            "windows" => header.starts_with(b"MZ"),
            _ => false,
        };
        if !native {
            return Err(Error::Integrity);
        }
        let installed = replace::install(&self.target, self.fresh.into_temp_path())?;
        match launch(&self.target, self.version) {
            Ok(child) => {
                installed.finish();
                Ok(child)
            }
            Err(_) => {
                installed.rollback().map_err(|_| Error::Rollback)?;
                Err(Error::Restart)
            }
        }
    }
}

fn temporary_file(destination: &Path) -> Result<NamedTempFile, Error> {
    Ok(tempfile::Builder::new()
        .prefix(".nightingale-")
        .tempfile_in(destination.parent().ok_or(Error::Write)?)?)
}

fn launch(target: &Path, version: String) -> io::Result<Child> {
    let mut child = Command::new(target)
        .arg(RESTART)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    if let Some(output) = child.stdout.take()
        && confirmed(output, version)
    {
        return Ok(child);
    }
    if child.try_wait()?.is_none() {
        child.kill()?;
        child.wait()?;
    }
    Err(io::Error::from(io::ErrorKind::InvalidData))
}

fn confirmed(mut output: ChildStdout, version: String) -> bool {
    let (sender, receiver) = mpsc::sync_channel(1);
    let reader = std::thread::Builder::new().spawn(move || {
        let expected = format!("Nightingale/{version}\n");
        let mut received = vec![0; expected.len()];
        if output.read_exact(&mut received).is_ok() && received == expected.as_bytes() {
            let _ = sender.send(());
        }
    });
    reader.is_ok() && receiver.recv_timeout(Duration::from_secs(15)).is_ok()
}

// The old window owns the write end until shutdown, including the last theme save.
// Wait before opening the database, media session and OBS listener in the new process.
pub(crate) fn wait_for_parent() {
    if std::env::args_os().nth(1).is_some_and(|arg| arg == RESTART) {
        let mut input = std::io::stdin().lock();
        if !input.is_terminal() {
            let mut output = std::io::stdout().lock();
            if writeln!(output, "Nightingale/{}", env!("CARGO_PKG_VERSION")).is_err()
                || output.flush().is_err()
                || input.read(&mut [0]).is_err()
            {
                eprintln!(r#"{{"event":"update_wait_failed"}}"#);
            }
        }
    }
}
