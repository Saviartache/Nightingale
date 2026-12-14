mod query;

use super::*;
use iced::widget::operation;
pub(super) use query::lookup;
use query::{fetch, remote};
use std::collections::HashSet;

#[cfg(test)]
#[path = "../../../tests/app/catalog.rs"]
mod tests;

#[derive(Clone)]
pub struct Results {
    tracks: Vec<Track>,
    playlists: Vec<(i64, String)>,
    more: bool,
    append: bool,
    local_count: usize,
}

impl Model {
    pub(super) fn navigate(&mut self, page: Page) -> Task<Message> {
        self.catalog.page = if let Page::Search(query) = &page
            && let Some((provider, id)) = self.providers.playlist_link(query)
        {
            Page::PublicPlaylist(provider, id)
        } else {
            page
        };
        self.catalog.first = 0;
        self.catalog.more = false;
        self.catalog.visible = 24;
        self.catalog.tracks.clear();
        self.dialog = None;
        Task::batch([
            self.load(false),
            operation::snap_to("songs", operation::RelativeOffset::START),
        ])
    }

    pub(super) fn rows(&self) -> &[Track] {
        if self.catalog.page == Page::Queue {
            &self.player.queue.tracks
        } else {
            &self.catalog.tracks
        }
    }

    pub(super) fn range(&self) -> std::ops::Range<usize> {
        self.range_for(self.rows().len())
    }

    pub(super) fn range_for(&self, len: usize) -> std::ops::Range<usize> {
        let start = self
            .catalog
            .first
            .min(len.saturating_sub(self.catalog.visible));
        start.saturating_sub(4)..(start + self.catalog.visible + 4).min(len)
    }

    pub(super) fn load(&mut self, append: bool) -> Task<Message> {
        let catalog = &mut self.catalog;
        if let Some(task) = catalog.request.take() {
            task.abort();
        }
        catalog.generation = catalog.generation.wrapping_add(1);
        let ticket = catalog.generation;
        let offset = if append { catalog.local_count } else { 0 };
        let future = fetch(
            self.db.clone(),
            self.providers.clone(),
            catalog.page.clone(),
            offset,
        );
        let (task, handle) = Task::perform(future, move |r| Message::Loaded(ticket, r)).abortable();
        catalog.request = Some(handle);
        task
    }

    pub(super) fn loaded(&mut self, ticket: u64, result: Result<Results, String>) -> Task<Message> {
        if ticket != self.catalog.generation {
            return Task::none();
        }
        self.catalog.request = None;
        let mut data = match result {
            Ok(data) => data,
            Err(error) => {
                self.notify(Err(error));
                return self.load_art();
            }
        };
        if data.append {
            self.catalog.tracks.append(&mut data.tracks);
        } else {
            self.catalog.tracks = data.tracks;
        }
        self.catalog.playlists = data.playlists;
        self.catalog.local_count = data.local_count;
        self.catalog.more = data.more;
        if !data.append
            && let Page::Search(query) = &self.catalog.page
        {
            let search = remote(self.db.clone(), self.providers.clone(), query.clone());
            let (task, handle) =
                Task::perform(search, move |result| Message::Remote(ticket, result)).abortable();
            self.catalog.request = Some(handle);
            return Task::batch([task, self.load_art()]);
        }
        self.load_art()
    }

    pub(super) fn remote_loaded(
        &mut self,
        ticket: u64,
        result: Result<Vec<Track>, String>,
    ) -> Task<Message> {
        if ticket != self.catalog.generation {
            return Task::none();
        }
        self.catalog.request = None;
        match result {
            Ok(found) => {
                let mut seen: HashSet<_> =
                    self.catalog.tracks.iter().map(|t| t.id.clone()).collect();
                self.catalog
                    .tracks
                    .extend(found.into_iter().filter(|t| seen.insert(t.id.clone())));
            }
            Err(error) => self.notify(Err(error)),
        }
        self.load_art()
    }
}
