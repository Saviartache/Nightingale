use std::time::{Duration, Instant};

use tokio::fs::OpenOptions;
use tokio::io::{AsyncWriteExt, BufWriter};
use tokio::sync::watch;

use super::response::{self, MAX_BYTES, Source};
use super::scheduler::{Outcome, Stop};
use super::{Context, DownloadEvent, Failure, Job, Status, files};

type Control = watch::Receiver<Option<Stop>>;

pub(super) async fn run(ctx: &mut Context, job: &mut Job, mut stop: Control) -> Outcome {
    if let Some(copy) = files::existing(ctx, job).await? {
        files::remove_part(&job.part(&ctx.storage)?).await?;
        return Ok(Some(copy));
    }
    if job.ready.is_none() {
        ctx.progress(job, Status::Running).await?;
        let source = tokio::select! {
            _ = stop.changed() => return Ok(None),
            result = open(ctx, job) => result?,
        };
        if !download(ctx, job, source, &mut stop).await? {
            return Ok(None);
        }
    }
    files::publish(ctx, job).await.map(Some)
}

async fn open(ctx: &mut Context, job: &mut Job) -> Result<Source, Failure> {
    let (url, segments) = job.resolve(ctx).await?;
    let provider = &job.spec.track.provider;
    if ctx.filters.enabled(provider) {
        if let Err(error) = ctx.filters.refresh().await {
            ctx.emit(DownloadEvent::Error(error)).await?;
        }
        if ctx.filters.blocked(provider, &url, &url, "media") {
            return Err("Источник заблокирован правилами фильтрации".into());
        }
    }
    let size = files::part_size(&job.part(&ctx.storage)?).await?;
    match segments {
        Some(segments) => Ok(Source::segments(segments)?),
        None => response::open(&ctx.client, job, size, &url).await,
    }
}

async fn download(
    ctx: &mut Context,
    job: &mut Job,
    mut source: Source,
    stop: &mut Control,
) -> Result<bool, Failure> {
    ctx.storage.ensure_dir("downloads")?;
    let file = OpenOptions::new()
        .create(true)
        .write(true)
        .append(source.offset > 0)
        .truncate(source.offset == 0)
        .open(job.part(&ctx.storage)?)
        .await
        .map_err(|e| e.to_string())?;
    if file.metadata().await.map_err(|e| e.to_string())?.len() != source.offset {
        return Err("Временный файл был изменён".into());
    }
    if job.etag != source.etag {
        job.etag = source.etag.take();
        ctx.save([&*job]).await?;
    }
    let mut writer = BufWriter::with_capacity(128 * 1024, file);
    let mut size = source.offset;
    let mut interval = Instant::now();
    let mut previous = size;
    loop {
        let chunk = tokio::select! {
            biased;
            _ = stop.changed() => {
                writer.flush().await.map_err(|e| e.to_string())?;
                return Ok(false);
            }
            data = source.chunk(size) => data,
        };
        let chunk = match chunk {
            Ok(Some(chunk)) => chunk,
            Ok(None) => break,
            Err(error) => {
                // Keep the received prefix so the next attempt can continue from it.
                writer.flush().await.map_err(|e| e.to_string())?;
                return Err(Failure::transient(error));
            }
        };
        let chunk = chunk.as_ref();
        size += chunk.len() as u64;
        if size > source.total.unwrap_or(MAX_BYTES) {
            return Err("Превышен допустимый размер файла".into());
        }
        writer.write_all(chunk).await.map_err(|e| e.to_string())?;
        let elapsed = interval.elapsed();
        if elapsed >= Duration::from_millis(250) {
            let speed = ((size - previous) as f64 / elapsed.as_secs_f64()) as u64;
            report(ctx, job, size, source.total, speed).await?;
            interval = Instant::now();
            previous = size;
        }
    }
    writer.flush().await.map_err(|e| e.to_string())?;
    if size == 0 || source.total.is_some_and(|expected| size != expected) {
        return Err(Failure::transient("Получен неполный файл"));
    }
    writer
        .get_ref()
        .sync_all()
        .await
        .map_err(|e| e.to_string())?;
    Ok(true)
}

async fn report(
    ctx: &mut Context,
    job: &Job,
    size: u64,
    total: Option<u64>,
    speed: u64,
) -> Result<(), String> {
    let mut progress = job.progress(Status::Running, size);
    progress.total = total;
    progress.bytes_per_second = speed;
    progress.eta_seconds = total
        .filter(|_| speed > 0)
        .map(|n| n.saturating_sub(size).div_ceil(speed));
    ctx.emit(DownloadEvent::Progress(progress)).await
}
