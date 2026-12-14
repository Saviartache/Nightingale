use super::{DISK, MAX_BINARY};
use std::fs::File;
#[cfg(any(not(target_os = "linux"), test))]
use std::io::{self, Read, Write};
use std::path::PathBuf;
#[cfg(any(target_os = "macos", target_os = "linux"))]
use std::process::Stdio;
use tempfile::NamedTempFile;
#[cfg(any(target_os = "macos", target_os = "linux"))]
use tokio::process::Command;

const INVALID: &str = "Некорректный архив FFmpeg";

pub(super) async fn extract(
    archive: File,
    member: String,
    dir: PathBuf,
) -> Result<NamedTempFile, String> {
    let output = NamedTempFile::new_in(dir).map_err(|_| DISK)?;
    #[cfg(target_os = "linux")]
    {
        untar(archive, member, output).await
    }
    #[cfg(not(target_os = "linux"))]
    {
        let output = tokio::task::spawn_blocking(move || {
            let mut output = output;
            unzip(archive, &member, &mut output)?;
            Ok::<_, String>(output)
        })
        .await
        .map_err(|_| INVALID)??;
        #[cfg(target_os = "macos")]
        verify_signature(output.path()).await?;
        Ok(output)
    }
}

#[cfg(any(not(target_os = "linux"), test))]
pub(super) fn unzip(archive: File, member: &str, output: &mut impl Write) -> Result<(), String> {
    let mut zip = zip::ZipArchive::new(archive).map_err(|_| INVALID)?;
    let file = zip.by_name(member).map_err(|_| INVALID)?;
    let size = file.size();
    if !file.is_file() || file.encrypted() || !(1..=MAX_BINARY).contains(&size) {
        return Err(INVALID.into());
    }
    if io::copy(&mut file.take(size + 1), output).map_err(|_| INVALID)? != size {
        return Err(INVALID.into());
    }
    Ok(())
}

#[cfg(target_os = "macos")]
async fn verify_signature(file: &std::path::Path) -> Result<(), String> {
    use tokio::time::{Duration, timeout};
    let mut verify = Command::new("/usr/bin/codesign");
    verify
        .args(["--verify", "--strict"])
        .arg("-R=anchor apple generic and certificate leaf[subject.OU] = \"KU3N25YGLU\"")
        .arg(file)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    let result = timeout(Duration::from_secs(10), verify.status()).await;
    if !matches!(result, Ok(Ok(status)) if status.success()) {
        return Err("Не удалось проверить подпись разработчика FFmpeg".into());
    }
    Ok(())
}

#[cfg(target_os = "linux")]
async fn untar(
    archive: File,
    member: String,
    output: NamedTempFile,
) -> Result<NamedTempFile, String> {
    use tokio::io::AsyncReadExt;
    let mut tar = Command::new("/usr/bin/tar");
    tar.args(["--extract", "--xz", "--to-stdout", "--file=-", "--"])
        .arg(member)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("XZ_DEFAULTS", "--memlimit-decompress=128MiB")
        .stdin(archive)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    let mut child = tar
        .spawn()
        .map_err(|_| "Для распаковки FFmpeg нужен tar с поддержкой xz")?;
    let mut stdout = child.stdout.take().ok_or(INVALID)?.take(MAX_BINARY + 1);
    let mut file = tokio::fs::File::from_std(output.reopen().map_err(|_| DISK)?);
    let size = tokio::io::copy(&mut stdout, &mut file)
        .await
        .map_err(|_| DISK)?;
    if !(1..=MAX_BINARY).contains(&size) || !child.wait().await.is_ok_and(|s| s.success()) {
        return Err(INVALID.into());
    }
    file.sync_all().await.map_err(|_| DISK)?;
    Ok(output)
}
