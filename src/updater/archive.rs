use super::Error;
use std::fs::File;
use std::io::{self, Read};
use std::process::{Command, Stdio};
use tempfile::NamedTempFile;

#[cfg(test)]
#[path = "../../tests/updater/archive.rs"]
mod tests;

pub(super) fn extract(
    archive: &NamedTempFile,
    member: &str,
    output: &mut File,
    limit: u64,
) -> Result<(), Error> {
    if member.split('/').any(|part| {
        matches!(part, "" | "." | "..")
            || !part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    }) {
        return Err(Error::Integrity);
    }

    // GNU tar needs explicit gzip for stdin. macOS bsdtar detects ZIP.
    let mut tar = Command::new("/usr/bin/tar");
    #[cfg(target_os = "linux")]
    tar.arg("-z");
    let mut child = tar
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .args(["-xOf", "-", "--no-recursion", "--", member])
        .stdin(archive.reopen()?)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let result = child
        .stdout
        .take()
        .ok_or(Error::Write)
        .and_then(|data| copy_member(data, output, limit));
    if result.is_err() {
        let _ = child.kill();
    }
    let status = child.wait()?;
    result?;
    status.success().then_some(()).ok_or(Error::Integrity)
}

fn copy_member(mut data: impl Read, output: &mut File, limit: u64) -> Result<(), Error> {
    let size = io::copy(&mut data.by_ref().take(limit), output)?;
    if size == 0 || data.read(&mut [0])? != 0 {
        return Err(Error::Integrity);
    }
    Ok(())
}
