use super::*;
use crate::downloads::{Download, DownloadEvent, Status};
use std::collections::HashSet;
use std::sync::Arc;

#[cfg(test)]
#[path = "../../tests/app/transfers.rs"]
mod tests;

fn resolved(result: Result<quality::Selection, String>, ask: bool) -> Message {
    match result {
        Ok(options) if !ask && options.len() == 1 => {
            Message::Transfer(Transfer::Automatic(Arc::new(options)))
        }
        Ok(options) => Message::Dialog(Some(Dialog::Quality(Arc::new(options), None))),
        Err(error) => Message::Notice(Err(error)),
    }
}

impl Model {
    pub(super) fn choose_quality(
        &mut self,
        tracks: impl Future<Output = Result<Vec<Track>, String>> + Send + 'static,
    ) -> Task<Message> {
        let providers = self.providers.clone();
        let ask = self.config.ask_quality;
        self.notify(Ok("Проверяем доступные форматы…".into()));
        Task::perform(
            async move { quality::Selection::resolve(providers, tracks.await?).await },
            move |result| resolved(result, ask),
        )
    }

    pub(super) fn can_download(&self, track: &Track) -> bool {
        track.local_path.is_none()
            && self
                .providers
                .get(&track.provider)
                .is_ok_and(|p| p.capabilities().download)
    }

    fn download_tracks(&self, index: Option<usize>) -> Vec<Track> {
        let rows = self.rows();
        if let Some(slot) = index {
            return rows
                .get(slot)
                .filter(|track| self.can_download(track))
                .into_iter()
                .cloned()
                .collect();
        }
        let mut seen = HashSet::new();
        (0..rows.len())
            .map(|rank| &rows[self.row_slot(rank)])
            .filter(|track| self.can_download(track) && seen.insert(track.id.as_str()))
            .take(quality::MAX_TRACKS + 1)
            .cloned()
            .collect()
    }

    pub(super) fn transfer(&mut self, action: Transfer) -> Task<Message> {
        let result = match action {
            Transfer::Pause(id) => self.manager.pause(id),
            Transfer::Resume(id) => self.manager.resume(id),
            Transfer::Cancel(id) => self.manager.cancel(id),
            Transfer::Queue(index) => {
                let tracks = self.download_tracks(index);
                return self.choose_quality(std::future::ready(Ok(tracks)));
            }
            Transfer::Automatic(options) => {
                if self.config.ask_quality || options.len() != 1 {
                    return Task::done(Message::Dialog(Some(Dialog::Quality(options, None))));
                }
                options.batch(None).and_then(|jobs| self.enqueue(jobs))
            }
            Transfer::Confirm(index) => {
                let Some(Dialog::Quality(options, _)) = &self.dialog else {
                    return Task::none();
                };
                let result = options.batch(index).and_then(|jobs| self.enqueue(jobs));
                if result.is_ok() {
                    self.dialog = None;
                }
                result
            }
        };
        if let Err(error) = result {
            self.notify(Err(error));
        }
        Task::none()
    }

    fn enqueue(&mut self, jobs: Vec<Download>) -> Result<(), String> {
        let count = jobs.len();
        if jobs
            .iter()
            .any(|job| self.providers.is_disabled(&job.track.provider))
        {
            return Err("Для загрузки включите провайдер в настройках".into());
        }
        self.manager.enqueue(jobs)?;
        self.notify(Ok(format!("Отправлено на загрузку · {count}")));
        Ok(())
    }

    pub(super) fn download_event(&mut self, event: DownloadEvent) -> Task<Message> {
        match event {
            DownloadEvent::Progress(progress) => {
                if self.downloads.len() >= 512 {
                    self.downloads.retain(|_, p| p.status != Status::Complete);
                }
                self.downloads.insert(progress.id.clone(), progress);
            }
            DownloadEvent::Removed(id) => {
                self.downloads.remove(&id);
            }
            DownloadEvent::Completed(track) => {
                self.notify(Ok(format!("Скачано · {}", track.title)));
                if matches!(
                    self.catalog.page,
                    Page::Downloaded | Page::Library | Page::Home
                ) {
                    return Task::batch([self.changed(track), self.load(false)]);
                }
                return self.changed(track);
            }
            DownloadEvent::Error(error) => self.notify(Err(error)),
            DownloadEvent::Stopped => {
                self.saving.stopped = true;
                return self.finish();
            }
        }
        Task::none()
    }
}
