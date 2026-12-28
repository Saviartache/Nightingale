use super::*;
use crate::core::engine::Recovery;

/// Automatic attempts to reopen the current track after a playback error.
#[derive(Default)]
pub(super) struct Retry {
    pub(super) recovery: Recovery,
    pub(super) online: bool,
    error: Option<String>,
}

impl Playback {
    /// The attempt number and the error that caused it, until audio starts again.
    pub(in crate::app) fn retrying(&self) -> Option<(usize, &str)> {
        let error = self.retry.error.as_deref()?;
        self.request
            .is_some()
            .then_some((self.retry.recovery.attempt(), error))
    }

    pub(super) fn recovered(&mut self) {
        self.retry.error = None;
    }
}

impl Model {
    /// Keeps the position and schedules the next attempt. Returns the error once
    /// all attempts have been used.
    pub(super) fn retry(&mut self, error: String) -> Result<Task<Message>, String> {
        let player = &mut self.player;
        let Some(track) = player.queue.current() else {
            return Err(error);
        };
        player.sources.forget(track);
        let Some(delay) = player.retry.recovery.retry(player.position) else {
            player.retry = Retry::default();
            return Err(error);
        };
        eprintln!(
            r#"{{"event":"playback_retry","attempt":{},"delay_ms":{}}}"#,
            player.retry.recovery.attempt(),
            delay.as_millis()
        );
        player.retry.error = Some(error);
        self.cancel_prefetch();
        // A failed lookup leaves nothing to interrupt and keeps its revision.
        if self.player.active {
            self.interrupt();
        }
        let revision = self.player.revision;
        let pause = tokio::time::sleep(delay);
        let (task, handle) = Task::perform(pause, move |()| Message::Reopen(revision)).abortable();
        self.player.request = Some(handle.abort_on_drop());
        self.publish();
        Ok(task)
    }

    pub(in crate::app) fn reopen(&mut self, revision: u64) -> Task<Message> {
        let player = &mut self.player;
        if revision != player.revision || player.request.take().is_none() {
            return Task::none();
        }
        let Some(track) = player.queue.current().cloned() else {
            return Task::none();
        };
        let online = player.retry.online;
        self.open(track, online)
    }
}
