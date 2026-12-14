use super::{Clock, Duration, Handle, mpsc, present, watch};
use crate::plugins::providers::video::MAX_BYTES;
use std::path::PathBuf;
use std::process::Stdio;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::time::timeout;

#[cfg(test)]
#[path = "../../../../tests/app/video.rs"]
mod tests;

pub(super) const WIDTH: u32 = 1280;
pub(super) const HEIGHT: u32 = 720;
const FPS: u64 = 24;
const DECODE_ERROR: &str = "Не удалось декодировать видеопоток";

pub(super) fn executable() -> Result<PathBuf, String> {
    let path = std::env::var_os("NIGHTINGALE_FFMPEG").map(PathBuf::from);
    if let Some(path) = path {
        return (path.is_absolute() && path.is_file())
            .then_some(path)
            .ok_or_else(|| "Проверьте путь NIGHTINGALE_FFMPEG".into());
    }
    let paths = std::env::var_os("PATH").unwrap_or_default();
    let name = if cfg!(windows) {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    };
    std::env::split_paths(&paths)
        .chain(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from))
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(name))
        .find(|path| path.is_file())
        .ok_or_else(|| {
            "Для видео включите автозагрузку FFmpeg в настройках или установите его вручную".into()
        })
}

fn open(program: PathBuf, position: u64) -> Result<Child, String> {
    let mut command = Command::new(program);
    #[cfg(windows)]
    command.creation_flags(0x08000000);
    let filter = format!(
        "fps={FPS},scale={WIDTH}:{HEIGHT}:force_original_aspect_ratio=decrease,pad={WIDTH}:{HEIGHT}:(ow-iw)/2:(oh-ih)/2"
    );
    // Only the application can open network connections. FFmpeg only sees the MP4 bytes.
    command
        .args(["-nostdin", "-v", "error", "-protocol_whitelist", "pipe"])
        .args(["-max_alloc", "67108864", "-max_pixels", "2073600"])
        .args(["-threads", "2", "-f", "mov", "-c:v", "h264", "-i", "pipe:0"])
        .args([
            "-ss",
            &format!("{}.{:03}", position / 1000, position % 1000),
        ])
        .args(["-an", "-sn", "-dn", "-vf", &filter, "-pix_fmt", "rgba"])
        .args(["-threads", "1", "-f", "rawvideo", "pipe:1"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|_| "Не удалось запустить FFmpeg".into())
}

pub(super) async fn play(
    program: PathBuf,
    response: reqwest::Response,
    rx: watch::Receiver<Clock>,
    output: mpsc::Sender<Handle>,
) -> Result<(), String> {
    let start = rx.borrow().position;
    let mut child = open(program, start)?;
    let input = child.stdin.take().ok_or(DECODE_ERROR)?;
    let stream = child.stdout.take().ok_or(DECODE_ERROR)?;
    tokio::try_join!(feed(response, input), frames(stream, start, rx, output))?;
    let status = timeout(Duration::from_secs(3), child.wait())
        .await
        .map_err(|_| DECODE_ERROR)?
        .map_err(|_| DECODE_ERROR)?;
    if !status.success() {
        return Err(DECODE_ERROR.into());
    }
    Ok(())
}

async fn feed(mut response: reqwest::Response, mut input: ChildStdin) -> Result<(), String> {
    let mut remaining = MAX_BYTES;
    if response.content_length().is_some_and(|len| len > MAX_BYTES) {
        return Err("Запись превышает лимит видео 512 МиБ".into());
    }
    while let Some(bytes) = response.chunk().await.map_err(|_| "Сбой чтения видео")?
    {
        remaining = remaining
            .checked_sub(bytes.len() as u64)
            .ok_or("Запись превышает лимит видео 512 МиБ")?;
        input.write_all(&bytes).await.map_err(|_| DECODE_ERROR)?;
    }
    Ok(())
}

async fn frames(
    mut stream: ChildStdout,
    start: u64,
    mut rx: watch::Receiver<Clock>,
    mut output: mpsc::Sender<Handle>,
) -> Result<(), String> {
    for index in 0.. {
        let mut pixels = vec![0; (WIDTH * HEIGHT * 4) as usize];
        let read = timeout(Duration::from_secs(25), stream.read_exact(&mut pixels))
            .await
            .map_err(|_| "Истекло время ожидания видео")?;
        match read {
            Ok(_) => {
                let target = start.saturating_add(index * 1000 / FPS);
                present(&mut rx, &mut output, target, pixels).await?;
            }
            Err(error) if index > 0 && error.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(_) => return Err(DECODE_ERROR.into()),
        }
    }
    Ok(())
}
