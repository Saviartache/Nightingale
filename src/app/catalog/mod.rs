mod filters;
mod navigation;
mod query;
mod rule;
mod search;
mod tabs;

use super::*;
pub(super) use filters::{Filter, PlaylistFilters};
use query::fetch;
pub(super) use query::lookup;
pub(super) use rule::{Rule, Sort};
pub(super) use search::{Matches, Search, validate_tracks};
use std::collections::HashSet;
use std::time::Duration;
pub(super) use tabs::Tabs;

#[cfg(test)]
#[path = "../../../tests/app/catalog.rs"]
mod tests;

#[derive(Clone)]
pub struct Results {
    tracks: Vec<Track>,
    detail: Option<crate::plugins::providers::CatalogPage>,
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
        uikit::widgets::scroll_list::visible_range(len, self.catalog.first, self.catalog.visible, 4)
    }

    pub(super) fn load(&mut self, append: bool) -> Task<Message> {
        let catalog = &mut self.catalog;
        catalog.show_loading |= append;
        catalog.generation = catalog.generation.wrapping_add(1);
        let ticket = catalog.generation;
        let offset = if append { catalog.local_count } else { 0 };
        let page = catalog.target();
        if let Some(id) = page.service_id() {
            self.filters.prepare(id);
        }
        let future = fetch(
            self.db.clone(),
            self.providers.clone(),
            page.clone(),
            offset,
        );
        let seconds = match page {
            Page::PublicPlaylist(..) | Page::Browse(..) => 120,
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
        self.catalog.smart = data.smart;
        self.catalog
            .set_playlists(data.playlists, &mut self.config.recent_playlists);
        self.catalog.local_count = data.local_count;
        self.catalog.more = data.more;
        if self.catalog.page == Page::Home && self.config.search_artists {
            return Task::batch([scroll, self.load_home(ticket)]);
        }
        let previous = self.catalog.tracks.len();
        if data.append && matches!(self.catalog.page, Page::Search(_)) {
            self.merge_tracks(data.tracks);
        } else if data.append {
            self.catalog.tracks.append(&mut data.tracks);
        } else {
            self.catalog.list_id = ticket;
            self.catalog.tracks = data.tracks;
            self.catalog.remote_page = None;
            self.catalog.items.clear();
            if let (Page::Browse(provider, item), Some(detail)) =
                (&mut self.catalog.page, data.detail)
            {
                if !detail.title.is_empty() {
                    item.title = detail.title;
                }
                if !detail.subtitle.is_empty() {
                    item.subtitle = detail.subtitle;
                }
                self.catalog
                    .items
                    .extend(detail.items.into_iter().map(|entry| (*provider, entry)));
                self.catalog.show_tracks &= !self.catalog.tracks.is_empty();
            }
            if self.catalog.page.filterable() {
                let picking = matches!(self.dialog, Some(Dialog::Artists));
                self.catalog
                    .filters
                    .load(data.keys, &self.catalog.tracks, picking);
                self.check_downloads();
            }
        }
        if !data.append && matches!(self.catalog.page, Page::Search(_)) {
            return Task::batch([scroll, self.start_search(), self.load_art()]);
        }
        let queue = if data.append {
            self.extend_catalog_queue(previous)
        } else {
            Task::none()
        };
        Task::batch([scroll, queue, self.load_art()])
    }

    fn load_home(&mut self, ticket: u64) -> Task<Message> {
        let db = self.db.clone();
        let providers = self.providers.clone();
        let (task, handle) = Task::perform(
            async move { crate::home::discover(&db, &providers).await },
            move |result| Message::HomeLoaded(ticket, result),
        )
        .abortable();
        self.catalog.request = Some(handle.abort_on_drop());
        self.catalog.show_loading = true;
        task
    }

    pub(super) fn home_loaded(
        &mut self,
        ticket: u64,
        result: Result<Vec<Track>, String>,
    ) -> Task<Message> {
        if ticket != self.catalog.generation || self.catalog.page != Page::Home {
            return Task::none();
        }
        self.catalog.request = None;
        self.catalog.show_loading = false;
        let tracks = match result {
            Ok(tracks) => tracks,
            Err(error) => return self.error(error),
        };
        self.catalog.list_id = ticket;
        self.catalog.first = 0;
        self.catalog.tracks = tracks;
        Task::batch([self.scroll_catalog(), self.load_art()])
    }

    fn merge_tracks(&mut self, mut found: Vec<Track>) {
        let known: HashSet<_> = self.catalog.tracks.iter().map(|t| t.id.as_str()).collect();
        let mut seen = HashSet::with_capacity(found.len());
        found.retain(|t| !known.contains(t.id.as_str()) && seen.insert(t.id.clone()));
        self.catalog.tracks.extend(found);
    }
}

pub(super) async fn bounded<T>(
    work: impl Future<Output = Result<T, String>>,
    seconds: u64,
) -> Result<T, String> {
    tokio::time::timeout(Duration::from_secs(seconds), work)
        .await
        .map_err(|_| "Время ожидания истекло. Обновите список или проверьте соединение")?
}
