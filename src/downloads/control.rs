use std::collections::{HashMap, HashSet, VecDeque};

use super::scheduler::{Scheduler, Stop, cancel};
use super::{CAPACITY, Context, Download, DownloadEvent, Job, files};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bulk {
    Pause,
    Resume,
    /// Restart failed downloads and those waiting for an automatic retry.
    Retry,
    Cancel,
}

impl Scheduler {
    /// Accepts the whole batch or nothing. A failed download with the same ID starts over.
    pub(super) async fn enqueue(
        &mut self,
        ctx: &mut Context,
        batch: Vec<Download>,
    ) -> Result<(), String> {
        let known: HashMap<_, _> = self
            .waiting
            .iter()
            .enumerate()
            .map(|(index, job)| (job.id().to_owned(), index))
            .collect();
        let mut seen = HashSet::with_capacity(batch.len());
        let mut failed = Vec::new();
        let mut fresh = Vec::new();
        for spec in batch {
            let id = &spec.track.id;
            if self.active.contains_key(id) || !seen.insert(id.clone()) {
                continue;
            }
            let known = known.get(id).copied();
            if known.is_some_and(|index| !self.waiting[index].failed()) {
                continue;
            }
            let mut job = Job::new(spec);
            job.admit(ctx)?;
            match known {
                Some(index) => failed.push((index, job)),
                None => fresh.push(job),
            }
        }
        if self.waiting.len() + self.active.len() + fresh.len() > CAPACITY {
            return Err("Очередь загрузок заполнена".into());
        }
        ctx.save(failed.iter().map(|(_, job)| job).chain(&fresh))
            .await?;
        for (index, job) in failed {
            ctx.progress(&job, job.status()).await?;
            self.waiting[index] = job;
        }
        for job in fresh {
            ctx.progress(&job, job.status()).await?;
            self.waiting.push_back(job);
        }
        Ok(())
    }

    pub(super) async fn control(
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
        if stop.is_some() {
            job.hold();
        } else {
            let provider = &job.spec.track.provider;
            if ctx.providers.is_disabled(provider) {
                return Err("Для продолжения загрузки включите провайдер в настройках".into());
            }
            self.cooldowns.remove(provider);
            job.queue();
        }
        commit(ctx, &self.waiting, &[index]).await
    }

    pub(super) async fn bulk(&mut self, ctx: &mut Context, action: Bulk) -> Result<(), String> {
        match action {
            Bulk::Pause => self.suspend(ctx, None).await,
            Bulk::Resume => self.release(ctx, |job| job.paused && !job.failed()).await,
            Bulk::Retry => self.release(ctx, |job| job.error.is_some()).await,
            Bulk::Cancel => self.clear(ctx).await,
        }
    }

    /// Pauses unfinished downloads, optionally from one provider only.
    pub(super) async fn suspend(
        &mut self,
        ctx: &mut Context,
        provider: Option<&str>,
    ) -> Result<(), String> {
        for active in self.active.values() {
            if provider.is_none_or(|id| active.provider == id) {
                active.stop(Stop::Pause);
            }
        }
        let mut changed = Vec::new();
        for (index, job) in self.waiting.iter_mut().enumerate() {
            if !job.paused && provider.is_none_or(|id| job.spec.track.provider == id) {
                job.hold();
                changed.push(index);
            }
        }
        commit(ctx, &self.waiting, &changed).await
    }

    async fn release(
        &mut self,
        ctx: &mut Context,
        selected: fn(&Job) -> bool,
    ) -> Result<(), String> {
        let mut changed = Vec::new();
        for (index, job) in self.waiting.iter_mut().enumerate() {
            if selected(job) && !ctx.providers.is_disabled(&job.spec.track.provider) {
                job.queue();
                changed.push(index);
            }
        }
        commit(ctx, &self.waiting, &changed).await
    }

    async fn clear(&mut self, ctx: &mut Context) -> Result<(), String> {
        for active in self.active.values() {
            active.control.send_replace(Some(Stop::Cancel));
        }
        let ids = self.waiting.iter().map(|job| job.id().to_owned()).collect();
        ctx.db.remove_downloads(ids).await?;
        let mut result = Ok(());
        for job in std::mem::take(&mut self.waiting) {
            let removed = files::remove_part(&job.part(&ctx.storage)?).await;
            result = result.and(removed);
            ctx.emit(DownloadEvent::Removed(job.id().into())).await?;
        }
        result
    }
}

async fn commit(
    ctx: &mut Context,
    waiting: &VecDeque<Job>,
    changed: &[usize],
) -> Result<(), String> {
    ctx.save(changed.iter().map(|&index| &waiting[index]))
        .await?;
    for &index in changed {
        let job = &waiting[index];
        ctx.progress(job, job.status()).await?;
    }
    Ok(())
}
