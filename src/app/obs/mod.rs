mod http;
mod server;
mod snapshot;
mod style;

#[cfg(test)]
#[path = "../../../tests/app/obs.rs"]
mod tests;

use super::{Message, Model, Task};
use futures::SinkExt;
use snapshot::Snapshot;
use tokio::sync::watch;

pub(super) const URL: &str = "http://127.0.0.1:6025/";
pub(super) const EDITOR: &str = "http://127.0.0.1:6025/editor";
const ADDRESS: &str = "127.0.0.1:6025";

#[derive(Default)]
pub(super) enum State {
    #[default]
    Off,
    Starting(watch::Sender<Snapshot>),
    Running(watch::Sender<Snapshot>),
    Stopping,
    Failed,
}

impl State {
    pub(super) fn running(&self) -> bool {
        matches!(self, Self::Running(_))
    }

    pub(super) fn failed(&self) -> bool {
        matches!(self, Self::Failed)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Ready { style_error: bool },
    Closed,
    Failed,
}

impl Model {
    pub(super) fn set_obs_enabled(&mut self, on: bool) -> Task<Message> {
        let changed = self.config.obs_enabled != on;
        self.config.obs_enabled = on;
        if !on {
            // Drop the only publisher. Wait for the listener to close before rebinding.
            self.obs = match self.obs {
                State::Failed | State::Off => State::Off,
                _ => State::Stopping,
            };
        }
        let start = self.start_obs();
        if changed {
            Task::batch([start, self.save_config()])
        } else {
            start
        }
    }

    pub(super) fn start_obs(&mut self) -> Task<Message> {
        if !self.config.obs_enabled || !matches!(self.obs, State::Off | State::Failed) {
            return Task::none();
        }
        let (sender, receiver) = watch::channel(Snapshot::new(self));
        self.obs = State::Starting(sender);
        let storage = self.storage.clone();
        let events = uikit::stream::channel(2, async move |mut events| {
            let result = server::run(ADDRESS, storage, receiver, &mut events).await;
            let end = match result {
                Ok(()) => Event::Closed,
                Err(_) => Event::Failed,
            };
            let _ = events.send(end).await;
        });
        Task::run(events, Message::Obs)
    }

    pub(super) fn obs_event(&mut self, event: Event) -> Task<Message> {
        match event {
            Event::Ready { style_error } => {
                if let State::Starting(sender) = &self.obs {
                    self.obs = State::Running(sender.clone());
                    if style_error {
                        self.notify(Err(self.config.language.obs_style_error().into()));
                    }
                }
            }
            Event::Closed | Event::Failed if matches!(self.obs, State::Stopping) => {
                self.obs = State::Off;
                return self.start_obs();
            }
            Event::Failed | Event::Closed => {
                self.obs = State::Failed;
                self.notify(Err(self.config.language.obs_failed().into()));
            }
        }
        Task::none()
    }

    pub(super) fn sync_obs(&self) {
        if let State::Starting(sender) | State::Running(sender) = &self.obs {
            sender.send_if_modified(|snapshot| snapshot.update(self));
        }
    }
}
