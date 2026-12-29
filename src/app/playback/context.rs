use super::*;
use std::collections::HashSet;

fn included(providers: &ProviderRegistry, provider: Option<&str>, track: &Track) -> bool {
    provider.is_none_or(|id| id == track.provider) && !providers.external_only(track)
}

// A provider page can arrive after Smart Queue has already prepared a batch.
// Keep played recommendations, and let new search results replace unplayed ones.
fn extend_after_suggestions<'a>(
    list: &mut Queue,
    previous: &[Track],
    found: impl Iterator<Item = &'a Track>,
) -> bool {
    let played = (0..=list.rank())
        .map(|rank| &list.tracks[list.slot(rank).unwrap()].id)
        .collect::<HashSet<_>>();
    let page: Vec<_> = found.filter(|t| !played.contains(&t.id)).collect();
    if page.is_empty() {
        return false;
    }
    let results: HashSet<_> = previous.iter().map(|t| &t.id).collect();
    list.retain_upcoming(|track| results.contains(&track.id));
    for track in page {
        list.push_row(track.clone());
    }
    true
}

impl Model {
    pub(in crate::app) fn follows_catalog(&self) -> bool {
        self.player.catalog_list == Some(self.catalog.list_id)
            && self.player.queue.context.is_some()
    }

    pub(super) fn play_catalog_track(&mut self, index: usize) -> Task<Message> {
        let Some(list) = self.catalog_queue(index, false) else {
            return Task::none();
        };
        let provider = self.catalog.page.service_id().map(str::to_owned);
        let player = &mut self.player;
        // Albums and artists opened from the results keep the search priority.
        let search = matches!(self.catalog.page, Page::Search(_) | Page::Browse(..));
        let resume = search
            && player.active
            && !player.playing
            && player
                .queue
                .current()
                .zip(list.current())
                .is_some_and(|(a, b)| a.id == b.id);
        if search {
            player.queue.play_search(list, provider, player.queued_only);
        } else {
            player.queue.play_from(list, provider, player.queued_only);
        }
        player.catalog_list = Some(self.catalog.list_id);
        player.continuation.added = 0;
        if resume {
            if player.recorded {
                player.queue.mark_played();
            }
            return Task::batch([self.save(true), self.handle_key(MediaKey::Play)]);
        }
        self.start(0, false, Write::Full)
    }

    fn catalog_queue(&self, index: usize, keep_playing: bool) -> Option<Queue> {
        let provider = self.catalog.page.service_id();
        let current = self.catalog.tracks.get(index)?;
        if !included(&self.providers, provider, current) {
            return None;
        }
        let mut tracks = Vec::with_capacity(self.row_count());
        let mut selected = None;
        for rank in 0..self.row_count() {
            let slot = self.row_slot(rank);
            let track = &self.catalog.tracks[slot];
            if !included(&self.providers, provider, track) {
                continue;
            }
            if slot == index {
                selected = Some(tracks.len());
            }
            tracks.push(track.clone());
        }
        if keep_playing && selected.is_none() {
            tracks.insert(0, current.clone());
            selected = Some(0);
        }
        Some(Queue::restore(tracks, selected?))
    }

    pub(in crate::app) fn extend_catalog_queue(&mut self, previous: usize) -> Task<Message> {
        if !self.follows_catalog() || previous >= self.catalog.tracks.len() {
            return Task::none();
        }
        let Some(context) = &mut self.player.queue.context else {
            return Task::none();
        };
        let provider = context.provider.as_deref();
        if provider != self.catalog.page.service_id() {
            return Task::none();
        }
        let (old, page) = self.catalog.tracks.split_at(previous);
        let found = page
            .iter()
            .filter(|t| included(&self.providers, provider, t));
        if context.search_end.is_some() && self.player.continuation.added > 0 {
            if !extend_after_suggestions(&mut context.list, old, found) {
                return Task::none();
            }
        } else {
            let before = context.list.tracks.len();
            for track in found {
                context.list.push_row(track.clone());
            }
            if before == context.list.tracks.len() {
                return Task::none();
            }
        }
        if self.player.continuation.waiting && self.step_queue(true, true) {
            return self.start(0, false, Write::Full);
        }
        Task::batch([self.save(true), self.prefetch()])
    }

    pub(in crate::app) fn refilter_queue(&mut self) -> Task<Message> {
        if !self.follows_catalog() {
            return Task::none();
        }
        let Some(context) = self.player.queue.context.as_ref() else {
            return Task::none();
        };
        let Some(mut list) = context.list.current().and_then(|current| {
            let slot = self
                .catalog
                .tracks
                .iter()
                .position(|t| t.id == current.id)?;
            self.catalog_queue(slot, true)
        }) else {
            return Task::none();
        };
        if self.player.queue.shuffle {
            list.toggle_shuffle();
        }
        if let Some(context) = &mut self.player.queue.context {
            context.list = list;
            context.boundary = None;
        }
        Task::batch([self.save(true), self.refresh_suggestions()])
    }
}
