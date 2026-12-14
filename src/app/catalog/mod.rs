mod query;

use super::*;
use iced::widget::operation;
pub(super) use query::lookup;
use query::{fetch, remote};
use std::collections::HashSet;
use std::time::Duration;

#[cfg(test)]
#[path = "../../../tests/app/catalog.rs"]
mod tests;

#[derive(Clone)]
pub struct Results {
    tracks: Vec<Track>,
    playlists: Vec<(i64, String)>,
    online_lists: Vec<(String, String)>,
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
        self.catalog.first = if self.catalog.page == Page::Queue {
            self.player.queue.rank().saturating_sub(2)
        } else {
            0
        };
        self.catalog.more = false;
        self.catalog.remote_offset = None;
        self.catalog.online_lists.clear();
        self.catalog.visible = 24;
        self.catalog.tracks.clear();
        self.dialog = None;
        Task::batch([self.load(false), self.scroll_catalog()])
    }

    pub(super) fn scroll_catalog(&self) -> Task<Message> {
        operation::scroll_to(
            "songs",
            operation::AbsoluteOffset {
                x: 0.0,
                y: self.catalog.first as f32 * ui::TRACK_ROW,
            },
        )
    }

    pub(super) fn row_slot(&self, rank: usize) -> usize {
        if self.catalog.page == Page::Queue {
            self.player.queue.slot(rank).unwrap_or(rank)
        } else {
            rank
        }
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
        let seconds = match catalog.page {
            Page::PublicPlaylist(..) | Page::AccountLists(_) | Page::AccountLikes(_) => 120,
            _ => 18,
        };
        let (task, handle) = Task::perform(bounded(future, seconds), move |r| {
            Message::Loaded(ticket, r)
        })
        .abortable();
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
        if data.append && matches!(self.catalog.page, Page::Search(_)) {
            self.merge_tracks(data.tracks);
        } else if data.append {
            self.catalog.tracks.append(&mut data.tracks);
        } else {
            self.catalog.tracks = data.tracks;
            self.catalog.remote_offset = None;
        }
        self.catalog.playlists = data.playlists;
        self.catalog.online_lists = data.online_lists;
        self.catalog.local_count = data.local_count;
        self.catalog.more = data.more;
        if !data.append && matches!(self.catalog.page, Page::Search(_)) {
            return Task::batch([self.search_remote(0), self.load_art()]);
        }
        self.load_art()
    }

    pub(super) fn search_remote(&mut self, offset: usize) -> Task<Message> {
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
        self.catalog.request = Some(handle);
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
        match result {
            Ok(found) => {
                let next = offset + query::REMOTE_SIZE;
                self.catalog.remote_offset =
                    (found.len() >= query::REMOTE_SIZE && next < 200).then_some(next);
                self.merge_tracks(found);
            }
            Err(error) => {
                self.catalog.remote_offset = Some(offset);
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
