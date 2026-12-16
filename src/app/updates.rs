use super::{Dialog, DownloadManager, Message, Model, Task};
use crate::updater::{self, Error, Prepared, Release};
use std::sync::Arc;

#[cfg(test)]
#[path = "../../tests/app/updates.rs"]
mod tests;

#[derive(Default)]
pub(super) enum State {
    #[default]
    Idle,
    Checking(uikit::task::Handle),
    Current,
    Available(Release),
    Downloading(uikit::task::Handle),
    Restarting,
    Failed(Error),
}

impl State {
    pub(super) fn cancel_request(&mut self) {
        if let Self::Checking(handle) | Self::Downloading(handle) = self {
            handle.abort();
            *self = Self::Idle;
        }
    }
}

#[derive(Clone)]
pub(crate) enum Action {
    Automatic(bool),
    Check,
    Checked(Result<Option<Release>, Error>),
    Install,
    Downloaded(Result<Arc<Prepared>, Error>),
}

impl Model {
    pub(super) fn startup_check(&mut self) -> Task<Message> {
        if self.config.check_updates && matches!(self.updates, State::Idle) {
            return self.update_release(Action::Check);
        }
        Task::none()
    }

    pub(super) fn update_release(&mut self, action: Action) -> Task<Message> {
        match action {
            Action::Automatic(on) if self.config.check_updates != on => {
                self.config.check_updates = on;
                return self.save_config();
            }
            Action::Check
                if matches!(
                    self.updates,
                    State::Idle | State::Current | State::Failed(_)
                ) =>
            {
                let (task, handle) = Task::perform(updater::check(), |result| {
                    Message::Updates(Action::Checked(result))
                })
                .abortable();
                self.updates = State::Checking(handle);
                return task;
            }
            Action::Checked(result) if matches!(self.updates, State::Checking(_)) => {
                self.updates = match result {
                    Ok(Some(release)) => {
                        if self.dialog.is_none() && !matches!(self.notice, Some((true, _))) {
                            self.dialog = Some(Dialog::Update(release.version.clone()));
                        }
                        State::Available(release)
                    }
                    Ok(None) => State::Current,
                    Err(error) => State::Failed(error),
                };
            }
            Action::Install => return self.install(),
            Action::Downloaded(result) if matches!(self.updates, State::Downloading(_)) => {
                return self.downloaded(result);
            }
            _ => {}
        }
        Task::none()
    }

    fn install(&mut self) -> Task<Message> {
        let (State::Available(release), Some(Dialog::Update(version))) =
            (&self.updates, &self.dialog)
        else {
            return Task::none();
        };
        if &release.version != version {
            return Task::none();
        }
        let download = updater::download(release.clone());
        let (task, handle) = Task::perform(download, |result| {
            Message::Updates(Action::Downloaded(result.map(Arc::new)))
        })
        .abortable();
        self.updates = State::Downloading(handle);
        self.dialog = None;
        task
    }

    fn downloaded(&mut self, result: Result<Arc<Prepared>, Error>) -> Task<Message> {
        let update = match result.and_then(|file| Arc::try_unwrap(file).map_err(|_| Error::Busy)) {
            Ok(update) => update,
            Err(error) => {
                self.updates = State::Failed(error);
                return self.error(error.message(self.config.language).into());
            }
        };
        let closing = self.close(false);
        if self.saving.closing {
            self.saving.install = Some(update);
            self.updates = State::Restarting;
        } else {
            self.updates = State::Idle;
        }
        closing
    }

    pub(super) fn restart(&mut self) -> Task<Message> {
        let Some(update) = self.saving.install.take() else {
            return Task::none();
        };
        Task::perform(update.restart(), |result| {
            Message::Restarted(result.map(Arc::new))
        })
    }

    pub(super) fn restart_failed(&mut self, error: Error) -> Task<Message> {
        self.saving.install = None;
        self.saving.closing = false;
        self.updates = State::Failed(error);
        self.notify(Err(error.message(self.config.language).into()));
        let (manager, events) = DownloadManager::new(
            self.storage.clone(),
            self.db.clone(),
            self.client.clone(),
            self.filters.clone(),
            self.config.download_limit,
            self.providers.clone(),
        );
        self.manager = manager;
        self.saving.stopped = false;
        let downloads = Task::run(events, |event| Message::Download(Box::new(event)));
        if self.saving.resume {
            Task::batch([downloads, self.resume_playback()])
        } else {
            downloads
        }
    }
}
