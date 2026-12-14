use std::collections::{HashMap, VecDeque};

use futures::{FutureExt, StreamExt, future::BoxFuture, stream::FuturesUnordered};
use tokio::sync::{mpsc, watch};

use super::{CAPACITY, Command, Context, Download, DownloadEvent, Job, Status, files, transfer};
use crate::core::Track;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Stop {
    Pause,
    Cancel,
    Shutdown,
}

pub(super) type Outcome = Result<Option<(Track, u64)>, String>;

struct Active {
    provider: String,
    control: watch::Sender<Option<Stop>>,
}

#[derive(Default)]
struct Scheduler {
    limit: usize,
    waiting: VecDeque<Job>,
    active: HashMap<String, Active>,
    running: FuturesUnordered<BoxFuture<'static, (Job, Outcome)>>,
}

pub(super) async fn run(
    context: &mut Context,
    mut commands: mpsc::Receiver<Command>,
    limit: usize,
) -> Result<(), String> {
    let mut scheduler = Scheduler {
        limit,
        ..Scheduler::default()
    };
    for data in context.db.downloads().await? {
        let job = serde_json::from_str(&data).map_err(|_| "Повреждена запись загрузки".to_owned());
        let result = match job {
            Ok(job) => scheduler.add(context, job, false).await,
            Err(error) => Err(error),
        };
        if let Err(error) = result {
            context.emit(DownloadEvent::Error(error)).await?;
        }
    }
    loop {
        scheduler.fill(context);
        let result = tokio::select! {
            command = commands.recv() => match command.unwrap_or(Command::Shutdown) {
                Command::Shutdown => break,
                Command::Limit(limit) => {
                    scheduler.limit = limit;
                    continue;
                }
                Command::Add(batch) => scheduler.enqueue(context, batch).await,
                Command::Resume(id) => scheduler.control(context, &id, None).await,
                Command::Pause(id) => scheduler.control(context, &id, Some(Stop::Pause)).await,
                Command::PauseProvider(id) => scheduler.pause_provider(context, id).await,
                Command::Cancel(id) => scheduler.control(context, &id, Some(Stop::Cancel)).await,
            },
            Some((job, result)) = scheduler.running.next(), if !scheduler.running.is_empty() => {
                scheduler.finish(context, job, result).await
            }
        };
        if let Err(error) = result {
            context.emit(DownloadEvent::Error(error)).await?;
        }
    }
    for active in scheduler.active.values() {
        active.control.send_modify(|stop| {
            stop.get_or_insert(Stop::Shutdown);
        });
    }
    while let Some((job, result)) = scheduler.running.next().await {
        scheduler.finish(context, job, result).await?;
    }
    Ok(())
}

impl Scheduler {
    async fn add(&mut self, ctx: &mut Context, mut job: Job, persist: bool) -> Result<(), String> {
        if self.active.contains_key(job.id()) || self.waiting.iter().any(|j| j.id() == job.id()) {
            return Ok(());
        }
        if self.waiting.len() + self.active.len() >= CAPACITY {
            return Err("Очередь загрузок заполнена".into());
        }
        job.spec.validate()?;
        if job.spec.url.is_some()
            && ctx
                .providers
                .registered_remote()
                .any(|p| p.id() == job.spec.track.provider && p.capabilities().temporary_urls)
        {
            return Err("Временная ссылка не может храниться в очереди".into());
        }
        let suspend = !job.paused && ctx.providers.is_disabled(&job.spec.track.provider);
        if persist || suspend {
            job.paused |= suspend;
            job.save(ctx).await?;
        }
        let status = if job.paused {
            Status::Paused
        } else {
            Status::Queued
        };
        ctx.progress(&job, status).await?;
        self.waiting.push_back(job);
        Ok(())
    }

    fn fill(&mut self, ctx: &Context) {
        while self.running.len() < self.limit {
            let Some(index) = self.waiting.iter().position(|job| {
                !job.paused && !ctx.providers.is_disabled(&job.spec.track.provider)
            }) else {
                break;
            };
            let Some(mut job) = self.waiting.remove(index) else {
                break;
            };
            let (sender, receiver) = watch::channel(None);
            self.active.insert(
                job.id().into(),
                Active {
                    provider: job.spec.track.provider.clone(),
                    control: sender,
                },
            );
            let mut context = ctx.clone();
            let future = async move {
                let result = transfer::run(&mut context, &mut job, receiver).await;
                (job, result)
            };
            self.running.push(future.boxed());
        }
    }

    async fn enqueue(&mut self, ctx: &mut Context, batch: Vec<Download>) -> Result<(), String> {
        for spec in batch {
            self.add(ctx, Job::new(spec), true).await?;
        }
        Ok(())
    }

    async fn pause_provider(&mut self, ctx: &mut Context, id: &str) -> Result<(), String> {
        for active in self.active.values().filter(|a| a.provider == id) {
            active.control.send_modify(|stop| {
                stop.get_or_insert(Stop::Pause);
            });
        }
        for job in &mut self.waiting {
            if !job.paused && job.spec.track.provider == id {
                job.paused = true;
                job.save(ctx).await?;
                ctx.progress(job, Status::Paused).await?;
            }
        }
        Ok(())
    }

    async fn control(
        &mut self,
        ctx: &mut Context,
        id: &str,
        stop: Option<Stop>,
    ) -> Result<(), String> {
        if let Some(active) = self.active.get(id) {
            if stop.is_some() {
                active.control.send_replace(stop);
            }
            return Ok(());
        }
        let Some(index) = self.waiting.iter().position(|j| j.id() == id) else {
            return Ok(());
        };
        let job = &mut self.waiting[index];
        if stop == Some(Stop::Cancel) {
            cancel(ctx, job).await?;
            self.waiting.remove(index);
            return Ok(());
        }
        if stop.is_none() && ctx.providers.is_disabled(&job.spec.track.provider) {
            return Err("Для продолжения загрузки включите провайдер в настройках".into());
        }
        job.paused = stop.is_some();
        job.save(ctx).await?;
        let status = if job.paused {
            Status::Paused
        } else {
            Status::Queued
        };
        ctx.progress(job, status).await
    }

    async fn finish(
        &mut self,
        ctx: &mut Context,
        mut job: Job,
        result: Outcome,
    ) -> Result<(), String> {
        let stop = self
            .active
            .remove(job.id())
            .and_then(|a| *a.control.borrow());
        if let Ok(Some((track, size))) = result {
            ctx.db.remove_download(job.id().into()).await?;
            let mut progress = job.progress(Status::Complete, size);
            progress.total = Some(size);
            ctx.emit(DownloadEvent::Progress(progress)).await?;
            return ctx.emit(DownloadEvent::Completed(track)).await;
        }
        match stop {
            Some(Stop::Shutdown) => return Ok(()),
            Some(Stop::Cancel) => return cancel(ctx, &job).await,
            _ => {}
        }
        let status = result.err().map_or(Status::Paused, Status::Failed);
        job.paused = true;
        job.save(ctx).await?;
        ctx.progress(&job, status).await?;
        self.waiting.push_back(job);
        Ok(())
    }
}

async fn cancel(ctx: &mut Context, job: &Job) -> Result<(), String> {
    files::remove_part(&job.part(&ctx.storage)?).await?;
    ctx.db.remove_download(job.id().into()).await?;
    ctx.emit(DownloadEvent::Removed(job.id().into())).await
}
