use super::*;
use crate::core::queue::Destination;

const RESTART_MS: u64 = 5_000;

pub(super) fn available(providers: &ProviderRegistry) -> impl Fn(&Track) -> bool + '_ {
    |track| track.local_path.is_some() || providers.can_stream(track)
}

pub(super) fn upcoming<'a>(queue: &'a Queue, providers: &ProviderRegistry) -> Option<&'a Track> {
    queue.upcoming_where(true, available(providers))
}

impl Playback {
    pub(in crate::app) fn append(&mut self, tracks: impl Iterator<Item = Track>) -> usize {
        let previous = self.queue.tracks.len();
        self.queue.tracks.reserve(tracks.size_hint().0);
        for track in tracks {
            self.queue.push(track);
        }
        if previous == 0 && !self.queue.tracks.is_empty() {
            self.queued_only = true;
            self.reset_position();
        }
        self.queue.tracks.len() - previous
    }
}

impl Model {
    fn neighbor(&self, forward: bool) -> Option<Destination> {
        self.player
            .queue
            .neighbor(forward, available(&self.providers))
    }

    pub(in crate::app) fn can_skip(&self, forward: bool) -> bool {
        if !forward && self.player.position > 0 {
            return self.player.active || self.player.queue.current().is_some();
        }
        self.neighbor(forward).is_some()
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
        if self
            .player
            .queue
            .tracks
            .get(index)
            .is_none_or(|t| self.providers.external_only(t))
            || !self.player.queue.select(index)
        {
            return Task::none();
        }
        let write = if self.player.queue.shuffle {
            Write::Full
        } else {
            Write::Position
        };
        self.start(0, false, write)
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
        if next {
            self.player.queue.insert_next(track);
        } else {
            self.player.queue.push(track);
        }
        if self.player.queue.tracks.len() == 1 {
            self.player.queued_only = true;
            self.player.reset_position();
        }
        let message = if next {
            "Трек будет следующим"
        } else {
            "Добавлено в конец очереди"
        };
        self.notify(Ok(message.into()));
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
        let count = self.player.append(tracks.cloned());
        if count == 0 {
            return self.error("У альбома нет доступных для очереди треков".into());
        }
        self.notify(Ok(format!("Добавлено в очередь · {count}")));
        Task::batch([self.save_appended(count), self.load_art(), self.prefetch()])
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
        let next = self.neighbor(true);
        if next.is_none() && queue.tracks.len() == 1 {
            return self.clear_queue();
        }
        let resume = self.player.playing || self.player.starting();
        self.stop();
        let queue = &mut self.player.queue;
        let moved =
            next.is_some_and(|target| queue.move_to(target, true, available(&self.providers)));
        // A catalog step can already have replaced the current row in place.
        if !moved || queue.index != index {
            queue.remove(index);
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
