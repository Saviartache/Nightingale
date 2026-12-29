use std::collections::{HashMap, VecDeque};

use futures::{FutureExt, StreamExt, future::BoxFuture, stream::FuturesUnordered};
use tokio::sync::{mpsc, watch};
use tokio::time::{Instant, sleep_until};

use super::{Command, Context, DownloadEvent, Failure, Job, Status, files, transfer};
use crate::core::Track;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Stop {
    Pause,
    Cancel,
    Shutdown,
}

pub(super) type Outcome = Result<Option<(Track, u64)>, Failure>;

pub(super) struct Active {
    pub provider: String,
    pub control: watch::Sender<Option<Stop>>,
}

impl Active {
    /// An earlier request, such as a cancellation, takes precedence.
    pub fn stop(&self, stop: Stop) {
        self.control.send_modify(|current| {
            current.get_or_insert(stop);
        });
    }
}

#[derive(Default)]
pub(super) struct Scheduler {
    limit: usize,
    pub waiting: VecDeque<Job>,
    pub active: HashMap<String, Active>,
    pub cooldowns: HashMap<String, Instant>,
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
        if let Err(error) = scheduler.restore(context, &data).await {
            context.emit(DownloadEvent::Error(error)).await?;
        }
    }
    loop {
        let wake = scheduler.fill(context);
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
                Command::PauseProvider(id) => scheduler.suspend(context, Some(id)).await,
                Command::Cancel(id) => scheduler.control(context, &id, Some(Stop::Cancel)).await,
                Command::All(action) => scheduler.bulk(context, action).await,
            },
            Some((job, result)) = scheduler.running.next(), if !scheduler.running.is_empty() => {
                scheduler.finish(context, job, result).await
            }
            () = due(wake) => continue,
        };
        if let Err(error) = result {
            context.emit(DownloadEvent::Error(error)).await?;
        }
    }
    for active in scheduler.active.values() {
        active.stop(Stop::Shutdown);
    }
    while let Some((job, result)) = scheduler.running.next().await {
        scheduler.finish(context, job, result).await?;
    }
    Ok(())
}

async fn due(wake: Option<Instant>) {
    match wake {
        Some(instant) => sleep_until(instant).await,
        None => std::future::pending().await,
    }
}

impl Scheduler {
    async fn restore(&mut self, ctx: &mut Context, data: &str) -> Result<(), String> {
        let mut job: Job = serde_json::from_str(data).map_err(|_| "Повреждена запись загрузки")?;
        if job.admit(ctx)? {
            ctx.save([&job]).await?;
        }
        ctx.progress(&job, job.status()).await?;
        self.waiting.push_back(job);
        Ok(())
    }

    /// Starts every ready job that fits and returns the time when the next one becomes ready.
    fn fill(&mut self, ctx: &Context) -> Option<Instant> {
        let now = Instant::now();
        self.cooldowns.retain(|_, until| *until > now);
        while self.running.len() < self.limit {
            let ready = |job| self.ready_at(ctx, job, now) == Some(now);
            let Some(mut job) = self
                .waiting
                .iter()
                .position(ready)
                .and_then(|index| self.waiting.remove(index))
            else {
                return self
                    .waiting
                    .iter()
                    .filter_map(|job| self.ready_at(ctx, job, now))
                    .min();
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
        None
    }

    fn ready_at(&self, ctx: &Context, job: &Job, now: Instant) -> Option<Instant> {
        let provider = &job.spec.track.provider;
        if job.paused || ctx.providers.is_disabled(provider) {
            return None;
        }
        let cooldown = self.cooldowns.get(provider).copied();
        Some(now.max(job.retry_at.max(cooldown).unwrap_or(now)))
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
        let failure = match result {
            Ok(Some((track, size))) => {
                ctx.db.remove_download(job.id().into()).await?;
                let mut progress = job.progress(Status::Complete, size);
                progress.total = Some(size);
                ctx.emit(DownloadEvent::Progress(progress)).await?;
                return ctx.emit(DownloadEvent::Completed(track)).await;
            }
            Ok(None) => None,
            Err(failure) => Some(failure),
        };
        match (stop, failure) {
            (Some(Stop::Shutdown), _) => return Ok(()),
            (Some(Stop::Cancel), _) => return cancel(ctx, &job).await,
            (None, Some(failure)) => {
                let now = Instant::now();
                if let Some(wait) = failure.cooldown() {
                    let provider = job.spec.track.provider.clone();
                    self.cooldowns.insert(provider, now + wait);
                }
                job.fail(failure, now);
            }
            _ => job.hold(),
        }
        let saved = ctx.save([&job]).await;
        ctx.progress(&job, job.status()).await?;
        self.waiting.push_back(job);
        saved
    }
}

pub(super) async fn cancel(ctx: &mut Context, job: &Job) -> Result<(), String> {
    files::remove_part(&job.part(&ctx.storage)?).await?;
    ctx.db.remove_download(job.id().into()).await?;
    ctx.emit(DownloadEvent::Removed(job.id().into())).await
}
