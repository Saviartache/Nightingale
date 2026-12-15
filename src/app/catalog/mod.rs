mod filters;
mod navigation;
mod query;
mod rule;

use super::*;
pub(super) use filters::{Filter, PlaylistFilters};
pub(super) use query::lookup;
use query::{fetch, remote};
pub(super) use rule::{Rule, Sort};
use std::collections::HashSet;
use std::time::Duration;

#[cfg(test)]
#[path = "../../../tests/app/catalog.rs"]
mod tests;

#[derive(Clone)]
pub struct Results {
    tracks: Vec<Track>,
    keys: Vec<rule::Key>,
    playlists: Vec<(i64, String)>,
    smart: BTreeMap<i64, Option<i64>>,
    more: bool,
    append: bool,
    local_count: usize,
}

impl Model {
    pub(super) fn row_slot(&self, rank: usize) -> usize {
        if self.catalog.page == Page::Queue {
            self.player.queue.slot(rank).unwrap_or(rank)
        } else {
            self.catalog
                .filters
                .slots()
                .map_or(rank, |slots| slots[rank])
        }
    }

    pub(super) fn row_count(&self) -> usize {
        self.catalog
            .filters
            .slots()
            .map_or(self.rows().len(), <[_]>::len)
    }

    pub(super) fn ordered_rows(&self) -> impl ExactSizeIterator<Item = &Track> {
        let rows = self.rows();
        (0..self.row_count()).map(move |rank| &rows[self.row_slot(rank)])
    }

    pub(super) fn rows(&self) -> &[Track] {
        if self.catalog.page == Page::Queue {
            &self.player.queue.tracks
        } else {
            &self.catalog.tracks
        }
    }

    pub(super) fn range(&self) -> std::ops::Range<usize> {
        self.range_for(self.row_count())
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
        catalog.show_loading |= append;
        catalog.generation = catalog.generation.wrapping_add(1);
        let ticket = catalog.generation;
        let offset = if append { catalog.local_count } else { 0 };
        let page = catalog.pending_page.as_ref().unwrap_or(&catalog.page);
        let future = fetch(
            self.db.clone(),
            self.providers.clone(),
            page.clone(),
            offset,
        );
        let seconds = match page {
            Page::PublicPlaylist(..) => 120,
            _ => 18,
        };
        let load = Task::perform(bounded(future, seconds), move |r| {
            Message::Loaded(ticket, r)
        });
        let (task, handle) = if catalog.pending_page.is_some() {
            Task::batch([load, navigation::loading_delay(ticket)])
        } else {
            load
        }
        .abortable();
        catalog.request = Some(handle.abort_on_drop());
        task
    }

    pub(super) fn loaded(&mut self, ticket: u64, result: Result<Results, String>) -> Task<Message> {
        if ticket != self.catalog.generation {
            return Task::none();
        }
        self.catalog.request = None;
        self.catalog.show_loading = false;
        let mut data = match result {
            Ok(data) => data,
            Err(error) => {
                self.catalog.pending_page = None;
                self.notify(Err(error));
                return self.load_art();
            }
        };
        let scroll = self.commit_page();
        if data.append && matches!(self.catalog.page, Page::Search(_)) {
            self.merge_tracks(data.tracks);
        } else if data.append {
            self.catalog.tracks.append(&mut data.tracks);
        } else {
            self.catalog.tracks = data.tracks;
            self.catalog.remote_page = None;
            if self.catalog.page.filterable() {
                let picking = matches!(self.dialog, Some(Dialog::Artists));
                self.catalog
                    .filters
                    .load(data.keys, &self.catalog.tracks, picking);
                self.check_downloads();
            }
        }
        self.catalog.smart = data.smart;
        self.catalog
            .set_playlists(data.playlists, &mut self.config.recent_playlists);
        self.catalog.local_count = data.local_count;
        self.catalog.more = data.more;
        if !data.append && matches!(self.catalog.page, Page::Search(_)) {
            return Task::batch([scroll, self.search_remote(0), self.load_art()]);
        }
        Task::batch([scroll, self.load_art()])
    }

    pub(super) fn more_remote(&mut self, ticket: u64, page: RemotePage) -> Task<Message> {
        if self.catalog.request.is_some()
            || ticket != self.catalog.generation
            || Some(page) != self.catalog.remote_page
        {
            return Task::none();
        }
        let offset = match page {
            RemotePage::Next(offset) => offset,
            RemotePage::Retry(offset) => {
                self.notice = None;
                offset
            }
        };
        self.search_remote(offset)
    }

    fn search_remote(&mut self, offset: usize) -> Task<Message> {
        let Page::Search(query) = &self.catalog.page else {
            return Task::none();
        };
        let ticket = self.catalog.generation;
        let search = remote(
            self.db.clone(),
            self.providers.clone(),
            query.clone(),
            offset,
        );
        let (task, handle) = Task::perform(bounded(search, 20), move |result| {
            Message::Remote(ticket, offset, result)
        })
        .abortable();
        self.catalog.show_loading = true;
        self.catalog.request = Some(handle.abort_on_drop());
        task
    }

    fn merge_tracks(&mut self, mut found: Vec<Track>) {
        let known: HashSet<_> = self.catalog.tracks.iter().map(|t| t.id.as_str()).collect();
        let mut seen = HashSet::with_capacity(found.len());
        found.retain(|t| !known.contains(t.id.as_str()) && seen.insert(t.id.clone()));
        self.catalog.tracks.extend(found);
    }

    pub(super) fn remote_loaded(
        &mut self,
        ticket: u64,
        offset: usize,
        result: Result<Vec<Track>, String>,
    ) -> Task<Message> {
        if ticket != self.catalog.generation {
            return Task::none();
        }
        self.catalog.request = None;
        self.catalog.show_loading = false;
        match result {
            Ok(found) => {
                let next = offset + query::REMOTE_SIZE;
                self.catalog.remote_page = (found.len() >= query::REMOTE_SIZE && next < 200)
                    .then_some(RemotePage::Next(next));
                self.merge_tracks(found);
            }
            Err(error) => {
                self.catalog.remote_page = Some(RemotePage::Retry(offset));
                self.notify(Err(error));
            }
        }
        self.load_art()
    }
}

async fn bounded<T>(
    work: impl Future<Output = Result<T, String>>,
    seconds: u64,
) -> Result<T, String> {
    tokio::time::timeout(Duration::from_secs(seconds), work)
        .await
        .map_err(|_| "Время ожидания истекло. Обновите список или проверьте соединение")?
}
