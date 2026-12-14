use super::*;
use crate::downloads::{DownloadEvent, Status};
use std::sync::Arc;

impl Model {
    pub(super) fn choose_quality(
        &mut self,
        tracks: impl Future<Output = Result<Vec<Track>, String>> + Send + 'static,
    ) -> Task<Message> {
        let providers = self.providers.clone();
        self.notify(Ok("Проверяем доступные форматы…".into()));
        Task::perform(
            async move { quality::Selection::resolve(providers, tracks.await?).await },
            |result| match result {
                Ok(options) => Message::Dialog(Some(Dialog::Quality(Arc::new(options)))),
                Err(error) => Message::Notice(Err(error)),
            },
        )
    }

    pub(super) fn can_download(&self, track: &Track) -> bool {
        track.local_path.is_none()
            && self
                .providers
                .get(&track.provider)
                .is_ok_and(|p| p.capabilities().download)
    }

    pub(super) fn transfer(&mut self, action: Transfer) -> Task<Message> {
        let result = match action {
            Transfer::Pause(id) => self.manager.pause(id),
            Transfer::Resume(id) => self.manager.resume(id),
            Transfer::Cancel(id) => self.manager.cancel(id),
            Transfer::Queue(index) => {
                let tracks = self
                    .rows()
                    .iter()
                    .enumerate()
                    .filter(|(i, t)| index.is_none_or(|j| j == *i) && self.can_download(t))
                    .take(513)
                    .map(|(_, t)| t.clone())
                    .collect::<Vec<_>>();
                return self.choose_quality(std::future::ready(Ok(tracks)));
            }
            Transfer::Confirm(index) => {
                let Some(Dialog::Quality(options)) = self.dialog.as_ref() else {
                    return Task::none();
                };
                let jobs = match options.batch(index) {
                    Ok(jobs) => jobs,
                    Err(error) => return self.error(error),
                };
                let count = jobs.len();
                if jobs
                    .iter()
                    .any(|job| self.providers.is_disabled(&job.track.provider))
                {
                    return self.error("Для загрузки включите провайдер в настройках".into());
                }
                if let Err(error) = self.manager.enqueue(jobs) {
                    return self.error(error);
                }
                self.dialog = None;
                self.notify(Ok(format!("Отправлено на загрузку · {count}")));
                return Task::none();
            }
        };
        if let Err(error) = result {
            self.notify(Err(error));
        }
        Task::none()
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
