use super::*;
use crate::player::Repeat;

#[derive(Default)]
pub(super) struct Saving {
    running: bool,
    pending: bool,
    rewrite: bool,
    pub(super) closing: bool,
    pub(super) stopped: bool,
    restore: bool,
}

impl Model {
    pub(super) fn save(&mut self, rewrite: bool) -> Task<Message> {
        self.saving.rewrite |= rewrite;
        if self.saving.running {
            self.saving.pending = true;
            return Task::none();
        }
        let queue = &self.player.queue;
        let index = queue.index;
        let position = self.player.position;
        let db = self.db.clone();
        let full = std::mem::take(&mut self.saving.rewrite);
        if queue.current().is_none() && !full {
            return Task::none();
        }
        let tracks = full.then(|| {
            queue
                .tracks
                .iter()
                .map(|t| self.providers.bookmark(t))
                .collect()
        });
        self.saving.running = true;
        Task::perform(
            async move {
                match tracks {
                    Some(tracks) => db.save_queue(tracks, index, position).await,
                    None => db.checkpoint(index, position).await,
                }
            },
            Message::Saved,
        )
    }

    pub(super) fn saved(&mut self, result: Result<(), String>) -> Task<Message> {
        self.saving.running = false;
        if let Err(error) = result {
            self.saving.rewrite = true;
            self.notify(Err(error));
        }
        if std::mem::take(&mut self.saving.pending) {
            return self.save(false);
        }
        self.finish()
    }

    pub(super) fn close(&mut self, restore: bool) -> Task<Message> {
        if self.saving.closing {
            return Task::none();
        }
        if !self.saving.stopped
            && let Err(error) = self.manager.shutdown()
        {
            self.notify(Err(error));
            return Task::none();
        }
        self.stop();
        self.saving.closing = true;
        self.saving.restore = restore;
        self.finish()
    }

    pub(super) fn finish(&mut self) -> Task<Message> {
        if !self.saving.closing
            || self.saving.running
            || !self.saving.stopped
            || self.importing != 0
        {
            return Task::none();
        }
        let queue = &self.player.queue;
        self.config.repeat = match queue.repeat {
            Repeat::All => "all",
            Repeat::One => "one",
            Repeat::Off => "off",
        }
        .into();
        self.config.shuffle = queue.shuffle;
        let storage = self.storage.clone();
        let config = self.config.clone();
        let db = self.db.clone();
        let restore = self.saving.restore;
        let tracks = queue
            .tracks
            .iter()
            .map(|t| self.providers.bookmark(t))
            .collect();
        let index = queue.index;
        let position = self.player.position;
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || storage.save_config(&config))
                    .await
                    .map_err(|e| e.to_string())??;
                if restore {
                    db.restore().await
                } else {
                    db.save_queue(tracks, index, position).await
                }
            },
            Message::Exit,
        )
    }
}
