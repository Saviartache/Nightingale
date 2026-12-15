use super::*;

fn included(providers: &ProviderRegistry, provider: Option<&str>, track: &Track) -> bool {
    provider.is_none_or(|id| id == track.provider) && !providers.external_only(track)
}

impl Model {
    pub(super) fn play_catalog_track(&mut self, index: usize) -> Task<Message> {
        let Some(list) = self.catalog_queue(index, false) else {
            return Task::none();
        };
        let provider = self.catalog.page.service_id().map(str::to_owned);
        self.player
            .queue
            .play_from(list, provider, self.player.queued_only);
        self.player.catalog_list = Some(self.catalog.list_id);
        self.player.continuation.added = 0;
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
        if self.player.catalog_list != Some(self.catalog.list_id)
            || previous >= self.catalog.tracks.len()
        {
            return Task::none();
        }
        let Some(context) = &mut self.player.queue.context else {
            return Task::none();
        };
        let provider = context.provider.as_deref();
        if provider != self.catalog.page.service_id() {
            return Task::none();
        }
        let before = context.list.tracks.len();
        for track in &self.catalog.tracks[previous..] {
            if included(&self.providers, provider, track) {
                context.list.push_row(track.clone());
            }
        }
        if before == context.list.tracks.len() {
            return Task::none();
        }
        if self.player.continuation.waiting && self.step_queue(true, true) {
            return self.start(0, false, Write::Full);
        }
        Task::batch([self.save(true), self.prefetch()])
    }

    pub(in crate::app) fn refilter_queue(&mut self) -> Task<Message> {
        if self.player.catalog_list != Some(self.catalog.list_id) {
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
