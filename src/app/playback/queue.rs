use super::*;
use crate::core::queue::{Destination, Repeat};

const RESTART_MS: u64 = 5_000;

pub(super) fn available(providers: &ProviderRegistry) -> impl Fn(&Track) -> bool + '_ {
    |track| track.local_path.is_some() || providers.can_stream(track)
}

pub(super) fn upcoming<'a>(queue: &'a Queue, providers: &ProviderRegistry) -> Option<&'a Track> {
    queue.upcoming_where(true, available(providers))
}

impl Playback {
    pub(in crate::app) fn append(&mut self, tracks: impl Iterator<Item = Track>) -> Option<Write> {
        let previous = self.queue.tracks.len();
        self.queue.tracks.reserve(tracks.size_hint().0);
        for track in tracks {
            self.queue.push_row(track);
        }
        let count = self.queue.tracks.len() - previous;
        if count == 0 {
            return None;
        }
        self.queued_only |= previous == 0;
        let reordered = self.queue.deduplicate(!self.queued_only);
        if self.queued_only {
            self.reset_position();
        }
        Some(if reordered {
            Write::Full
        } else {
            Write::Append(count)
        })
    }
}

impl Model {
    fn neighbor(&self, forward: bool) -> Option<Destination> {
        self.player
            .queue
            .neighbor(forward, available(&self.providers))
    }

    fn can_finish_search(&self) -> bool {
        self.player.is_playing()
            && self.player.queue.search_end().is_some()
            && self.player.queue.repeat == Repeat::Off
    }

    pub(in crate::app) fn can_skip(&self, forward: bool) -> bool {
        if !forward && self.player.position > 0 {
            return self.player.active || self.player.queue.current().is_some();
        }
        forward && self.can_finish_search() || self.neighbor(forward).is_some()
    }

    pub(super) fn skip_track(&mut self, forward: bool) -> Task<Message> {
        let before = self.player.queue.tracks.len();
        if (forward || self.player.position < RESTART_MS)
            && let Some(target) = self.neighbor(forward)
            && self
                .player
                .queue
                .move_to(target, forward, available(&self.providers))
        {
            let write = Write::step(&self.player.queue, before);
            self.player.queued_only = false;
            if self.player.playing || self.player.starting() {
                return self.start(0, false, write);
            }
            self.stop();
            self.player.reset_position();
            self.player.recorded = false;
            return Task::batch([self.persist(write), self.follow_queue()]);
        }
        if forward && self.can_finish_search() {
            return self.finish_track();
        }
        if !forward && self.player.position > 0 {
            return self.handle_key(MediaKey::Seek(0));
        }
        Task::none()
    }

    pub(super) fn step_queue(&mut self, forward: bool, ended: bool) -> bool {
        self.player
            .queue
            .step_where(forward, ended, available(&self.providers))
    }

    pub(super) fn play_queued(&mut self, index: usize) -> Task<Message> {
        let player = &mut self.player;
        let current = player.queue.index == index;
        if current && (player.playing || player.starting()) {
            return self.handle_key(MediaKey::Toggle);
        }
        let from_catalog = player.queue.context.is_some();
        if player
            .queue
            .tracks
            .get(index)
            .is_none_or(|t| self.providers.external_only(t))
            || !player.queue.play_queued(index)
        {
            return Task::none();
        }
        player.queue.set_queue_loop(!self.config.smart_queue);
        if from_catalog {
            player.catalog_list = None;
            player.continuation.added = 0;
        }
        if current && player.active {
            let resume = self.handle_key(MediaKey::Play);
            return if from_catalog {
                Task::batch([resume, self.save(true)])
            } else {
                resume
            };
        }
        let write = if from_catalog || player.queue.shuffle && !current {
            Write::Full
        } else {
            Write::Position
        };
        let position = if current { player.position } else { 0 };
        self.start(position, false, write)
    }

    // Smart Queue yields to a request added while playback waits for its lookup.
    fn start_waiting(&mut self) -> Option<Task<Message>> {
        (self.player.continuation.waiting && self.step_queue(true, true))
            .then(|| self.start(0, false, Write::Full))
    }

    pub(super) fn enqueue_track(&mut self, index: usize, next: bool) -> Task<Message> {
        let Some(track) = self
            .rows()
            .get(index)
            .filter(|t| !self.providers.external_only(t))
            .cloned()
        else {
            return Task::none();
        };
        let player = &mut self.player;
        if player.queue.current().is_some_and(|t| t.id == track.id) {
            if !player.queued_only || next {
                self.notify(Ok("Трек уже выбран".into()));
                return Task::none();
            }
            player.queue.remove(player.queue.index);
        }
        player.queued_only |= player.queue.tracks.is_empty();
        if next {
            player.queue.insert_next(track);
        } else {
            player.queue.push(track);
        }
        if player.queued_only {
            player.reset_position();
        }
        let message = if next {
            "Трек будет следующим"
        } else {
            "Добавлено в конец очереди"
        };
        self.notify(Ok(message.into()));
        if let Some(task) = self.start_waiting() {
            return task;
        }
        let save = if next {
            self.save(true)
        } else {
            self.save_appended(1)
        };
        Task::batch([save, self.load_art(), self.prefetch()])
    }

    pub(super) fn enqueue_album(&mut self) -> Task<Message> {
        if !self.catalog.page.is_album() || self.catalog.tracks.is_empty() {
            return Task::none();
        }
        let tracks = self
            .catalog
            .tracks
            .iter()
            .filter(|t| !self.providers.external_only(t));
        let Some(write) = self.player.append(tracks.cloned()) else {
            return self.error("У альбома нет доступных для очереди треков".into());
        };
        let message = if let Write::Append(count) = write {
            format!("Добавлено в очередь · {count}")
        } else {
            "Очередь обновлена".into()
        };
        self.notify(Ok(message));
        if let Some(task) = self.start_waiting() {
            return task;
        }
        Task::batch([self.persist(write), self.load_art(), self.prefetch()])
    }

    pub(super) fn clear_queue(&mut self) -> Task<Message> {
        self.stop();
        self.player.queue.clear();
        self.player.catalog_list = None;
        self.player.queued_only = false;
        self.player.continuation.added = 0;
        self.player.reset_position();
        if self.catalog.page == Page::Queue {
            self.catalog.first = 0;
        }
        self.notice = None;
        Task::batch([self.save(true), self.load_art()])
    }

    pub(super) fn remove_queued(&mut self, index: usize) -> Task<Message> {
        let queue = &self.player.queue;
        if index >= queue.tracks.len() {
            return Task::none();
        }
        if index != queue.index {
            self.player.queue.remove(index);
            return Task::batch([self.save(true), self.load_art(), self.prefetch()]);
        }
        let removed = queue.tracks[index].id.clone();
        let next = queue.neighbor(true, |track| {
            track.id != removed && available(&self.providers)(track)
        });
        if next.is_none() && queue.tracks.len() == 1 {
            return self.clear_queue();
        }
        let resume = self.player.playing || self.player.starting();
        self.stop();
        let queue = &mut self.player.queue;
        let moved =
            next.is_some_and(|target| queue.move_to(target, true, available(&self.providers)));
        // A catalog step can replace the row or move a previous occurrence past it.
        if !moved {
            queue.remove(index);
        } else if let Some(slot) = queue.tracks.iter().position(|track| track.id == removed)
            && slot != queue.index
        {
            queue.remove(slot);
        }
        if resume && moved {
            return self.start(0, false, Write::Full);
        }
        self.player.reset_position();
        Task::batch([self.save(true), self.follow_queue()])
    }

    pub(super) fn follow_queue(&mut self) -> Task<Message> {
        if self.catalog.page == Page::Queue && !self.fullscreen.open() {
            self.catalog.first = self.player.queue.rank().saturating_sub(2);
            return Task::batch([self.scroll_catalog(), self.load_art()]);
        }
        self.load_art()
    }
}
