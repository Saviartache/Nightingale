use super::*;
use crate::core::queue::Repeat;
use crate::database::{ContextCursor, PlaybackAppend, SavedPlayback};
use tokio::time::{Duration, Instant, sleep_until};

#[cfg(test)]
#[path = "../../tests/app/persistence.rs"]
mod tests;

#[derive(Clone, Copy)]
pub(super) enum Write {
    Position,
    Append(usize),
    Full,
}

impl Write {
    pub(super) fn step(queue: &Queue, before: usize) -> Self {
        if queue.tracks.len() == before {
            Self::Position
        } else if queue.index == before && queue.rank() == before {
            Self::Append(1)
        } else {
            Self::Full
        }
    }
}

#[derive(Default, PartialEq, Eq)]
enum ConfigWrite {
    #[default]
    Idle,
    Writing,
    Pending,
}

#[derive(Default)]
pub(super) struct Saving {
    config: ConfigWrite,
    grid_deadline: Option<Instant>,
    grid_timer_running: bool,
    running: Option<Write>,
    pending: Option<Write>,
    context: Option<ContextCursor>,
    slot_revision: u64,
    pub(super) closing: bool,
    pub(super) stopped: bool,
    pub(super) removals: usize,
    pub(super) install: Option<crate::updater::Prepared>,
    pub(super) child: Option<std::sync::Arc<std::process::Child>>,
    restore: bool,
    pub(super) resume: bool,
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

    pub(super) fn persist(&mut self, write: Write) -> Task<Message> {
        use Write::*;
        if !self.config.restore_queue {
            return Task::none();
        }
        let Some(write) = self.saving.schedule(write) else {
            return Task::none();
        };
        let queue = &self.player.queue;
        let index = queue.index;
        let context = queue.context.as_ref().and_then(|c| {
            Some(ContextCursor {
                slot: c.slot?,
                index: c.list.index,
                boundary: c.boundary,
                search_end: c.search_end,
            })
        });
        let moved = context != self.saving.context;
        let search_changed =
            context.and_then(|c| c.search_end) != self.saving.context.and_then(|c| c.search_end);
        let write = match write {
            _ if self.saving.slot_revision != queue.slot_revision => Full,
            Position if search_changed || moved && context.is_none_or(|c| c.slot != index) => Full,
            _ => write,
        };
        let position = self.player.position;
        let db = self.db.clone();
        let task = match write {
            Position if queue.current().is_none() => return Task::none(),
            Position if moved && let Some(cursor) = context => {
                let track = self.providers.bookmark(&queue.tracks[index]);
                Task::perform(
                    async move {
                        db.checkpoint_context(index, position, track, cursor.index)
                            .await
                    },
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
                if moved && context.is_none_or(|cursor| cursor.slot < offset) {
                    return self.save(true);
                }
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
                let append = PlaybackAppend {
                    offset,
                    last,
                    shuffle,
                    tracks,
                    index,
                    position_ms: position,
                    context: context.filter(|_| moved),
                };
                Task::perform(
                    async move { db.append_playback(append).await },
                    Message::Saved,
                )
            }
        };
        self.saving.context = context;
        self.saving.slot_revision = queue.slot_revision;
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

    pub(super) fn schedule_grid_save(&mut self) -> Task<Message> {
        self.saving.grid_deadline = Some(Instant::now() + Duration::from_millis(300));
        // A drag only moves the deadline. Reuse the timer even if another
        // preference saved a snapshot between two edits.
        if self.saving.grid_timer_running {
            return Task::none();
        }
        self.save_grid_when_idle()
    }

    pub(super) fn save_grid_when_idle(&mut self) -> Task<Message> {
        self.saving.grid_timer_running = false;
        let Some(deadline) = self.saving.grid_deadline else {
            return Task::none();
        };
        if Instant::now() >= deadline {
            return self.save_config();
        }
        self.saving.grid_timer_running = true;
        Task::perform(async move { sleep_until(deadline).await }, |()| {
            Message::Preference(preferences::Action::SaveGrid)
        })
    }

    pub(super) fn save_config(&mut self) -> Task<Message> {
        self.saving.grid_deadline = None;
        if self.saving.config != ConfigWrite::Idle {
            self.saving.config = ConfigWrite::Pending;
            return Task::none();
        }
        self.saving.config = ConfigWrite::Writing;
        Task::perform(self.write_config(), Message::ConfigSaved)
    }

    pub(super) fn config_saved(&mut self, result: Result<(), String>) -> Task<Message> {
        let previous = std::mem::take(&mut self.saving.config);
        if let Err(error) = result {
            self.notify(Err(format!("Не удалось сохранить настройки · {error}")));
        }
        if previous == ConfigWrite::Pending && !self.saving.closing {
            return self.save_config();
        }
        self.finish()
    }

    fn write_config(&self) -> impl Future<Output = Result<(), String>> + use<> {
        let storage = self.storage.clone();
        let mut config = self.config.clone();
        config.repeat = match self.player.queue.repeat {
            Repeat::All => "all",
            Repeat::One => "one",
            Repeat::Off => "off",
        }
        .into();
        config.shuffle = self.player.queue.shuffle;
        async move {
            tokio::task::spawn_blocking(move || storage.save_config(&config))
                .await
                .map_err(|e| e.to_string())?
        }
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
        self.updates.cancel_request();
        self.saving.resume = self.player.is_playing();
        self.saving.grid_deadline = None;
        self.saving.grid_timer_running = false;
        self.stop();
        self.saving.closing = true;
        self.saving.restore = restore;
        self.finish()
    }

    pub(super) fn finish(&mut self) -> Task<Message> {
        if !self.saving.closing
            || self.saving.config != ConfigWrite::Idle
            || self.saving.running.is_some()
            || !self.saving.stopped
            || self.saving.removals != 0
            || self.importing != 0
        {
            return Task::none();
        }
        let config = self.write_config();
        let db = self.db.clone();
        let restore = self.saving.restore;
        let session = if self.config.restore_queue && !restore {
            SavedPlayback {
                queue: self.player.queue.snapshot(|t| self.providers.bookmark(t)),
                position_ms: self.player.position,
                resume: self.saving.resume,
            }
        } else {
            SavedPlayback::default()
        };
        Task::perform(
            async move {
                config.await?;
                if restore {
                    db.restore().await
                } else {
                    db.save_session(session).await
                }
            },
            Message::Exit,
        )
    }
}
