use super::*;
use crate::core::queue::Repeat;

#[cfg(test)]
#[path = "../../tests/app/persistence.rs"]
mod tests;

#[derive(Clone, Copy)]
enum Write {
    Position,
    Append(usize),
    Full,
}

#[derive(Default)]
pub(super) struct Saving {
    running: Option<Write>,
    pending: Option<Write>,
    context_index: Option<usize>,
    pub(super) closing: bool,
    pub(super) stopped: bool,
    pub(super) removals: usize,
    restore: bool,
}

impl Saving {
    fn schedule(&mut self, write: Write) -> Option<Write> {
        use Write::*;
        let next = match (self.pending.take(), write) {
            (None | Some(Position), next) | (Some(next), Position) => next,
            (Some(Append(a)), Append(b)) => Append(a.saturating_add(b)),
            _ => Full,
        };
        if self.running.is_some() {
            self.pending = Some(next);
            return None;
        }
        Some(next)
    }
}

impl Model {
    pub(super) fn save(&mut self, rewrite: bool) -> Task<Message> {
        use Write::*;
        self.persist(if rewrite { Full } else { Position })
    }

    pub(super) fn save_appended(&mut self, count: usize) -> Task<Message> {
        if count == 0 {
            return Task::none();
        }
        self.persist(Write::Append(count))
    }

    fn persist(&mut self, write: Write) -> Task<Message> {
        use Write::*;
        if !self.config.restore_queue {
            return Task::none();
        }
        let Some(write) = self.saving.schedule(write) else {
            return Task::none();
        };
        let queue = &self.player.queue;
        let index = queue.index;
        let context_index = queue.context.as_ref().map(|context| context.list.index);
        let moved = context_index != self.saving.context_index;
        let write = match write {
            Append(_) if moved => Full,
            Position if moved && queue.context.as_ref().and_then(|c| c.slot) != Some(index) => Full,
            _ => write,
        };
        let position = self.player.position;
        let db = self.db.clone();
        let task = match write {
            Position if queue.current().is_none() => return Task::none(),
            Position if moved && let Some(slot) = context_index => {
                let track = self.providers.bookmark(&queue.tracks[index]);
                Task::perform(
                    async move { db.checkpoint_context(index, position, track, slot).await },
                    Message::Saved,
                )
            }
            Position => Task::perform(
                async move { db.checkpoint(index, position).await },
                Message::Saved,
            ),
            Full => {
                let snapshot = queue.snapshot(|t| self.providers.bookmark(t));
                Task::perform(
                    async move { db.save_playback(snapshot, position).await },
                    Message::Saved,
                )
            }
            Append(count) => {
                let offset = queue.tracks.len().saturating_sub(count);
                let Some(slot) = offset.checked_sub(1).and_then(|i| queue.slot(i)) else {
                    return self.save(true);
                };
                if queue.shuffle && (offset..queue.tracks.len()).any(|i| queue.slot(i) != Some(i)) {
                    return self.save(true);
                }
                let last = (slot, queue.tracks[slot].id.clone());
                let shuffle = queue.shuffle;
                let tracks = queue.tracks[offset..]
                    .iter()
                    .map(|track| self.providers.bookmark(track))
                    .collect();
                Task::perform(
                    async move {
                        db.append_playback(offset, last, shuffle, tracks, index, position)
                            .await
                    },
                    Message::Saved,
                )
            }
        };
        self.saving.context_index = context_index;
        self.saving.running = Some(write);
        task
    }

    pub(super) fn saved(&mut self, result: Result<(), String>) -> Task<Message> {
        let previous = self.saving.running.take();
        let mut retry = self.saving.pending.is_some();
        if let Err(error) = result {
            self.saving.pending = Some(Write::Full);
            if matches!(previous, Some(Write::Append(_))) {
                retry = true;
            } else {
                self.notify(Err(error));
            }
        }
        if retry && self.config.restore_queue && !self.saving.closing {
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
            || self.saving.running.is_some()
            || !self.saving.stopped
            || self.saving.removals != 0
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
        let snapshot = if config.restore_queue {
            queue.snapshot(|t| self.providers.bookmark(t))
        } else {
            Queue::default()
        };
        let position = self.player.position;
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || storage.save_config(&config))
                    .await
                    .map_err(|e| e.to_string())??;
                if restore {
                    db.restore().await
                } else {
                    db.save_playback(snapshot, position).await
                }
            },
            Message::Exit,
        )
    }
}
