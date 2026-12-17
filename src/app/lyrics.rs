use super::{Message, Model, Task, Track, artists, chrome};
use crate::lyrics::{Song, lookup, search_url};
use crate::plugins::providers::web;
use std::sync::Arc;

#[cfg(test)]
#[path = "../../tests/app/lyrics.rs"]
mod tests;

pub(crate) type Response = Result<Option<Arc<Song>>, ()>;

#[derive(Default)]
pub(super) enum Status {
    #[default]
    Idle,
    Loading(uikit::task::Handle),
    Ready(Arc<Song>),
    InvalidMetadata,
    Missing,
    Failed,
}

#[derive(Default)]
pub(super) struct State {
    ticket: u64,
    title: Arc<str>,
    artist: Arc<str>,
    search: Option<reqwest::Url>,
    pub(super) status: Status,
}

fn credits(track: &Track) -> (&str, &str) {
    let title = track.title.trim();
    let artist = track.artist.trim();
    if (artist.is_empty()
        || matches!(track.provider.as_str(), "youtube" | "soundcloud")
            && !artist.ends_with(" - Topic"))
        && let Some((performer, song)) = artists::credited(title)
    {
        return (song.trim(), performer);
    }
    (title, artist)
}

impl State {
    pub(super) fn reset(&mut self) {
        if let Status::Loading(handle) = &self.status {
            handle.abort();
        }
        self.status = Status::Idle;
    }

    fn sync(&mut self, client: &reqwest::Client, track: Option<&Track>) -> Option<Task<Message>> {
        let Some(track) = track else {
            if !matches!(self.status, Status::Idle | Status::Ready(_)) {
                self.reset();
            }
            return None;
        };
        let (title, artist) = credits(track);
        if !matches!(self.status, Status::Idle)
            && self.title.as_ref() == title
            && self.artist.as_ref() == artist
        {
            return None;
        }
        self.reset();
        self.ticket = self.ticket.wrapping_add(1);
        self.title = title.into();
        self.artist = artist.into();
        self.search = search_url(title, artist);
        if self.search.is_none() {
            self.status = Status::InvalidMetadata;
            return None;
        }

        let ticket = self.ticket;
        let client = client.clone();
        let title = self.title.clone();
        let artist = self.artist.clone();
        let (task, handle) = Task::future(async move {
            let result = lookup(&client, &title, &artist)
                .await
                .map(|song| song.map(Arc::new))
                .map_err(|_| ());
            Message::LyricsLoaded(ticket, result)
        })
        .abortable();
        self.status = Status::Loading(handle.abort_on_drop());
        Some(task)
    }

    pub(super) fn loaded(&mut self, ticket: u64, result: Response) {
        if self.ticket != ticket || !matches!(self.status, Status::Loading(_)) {
            return;
        }
        self.status = match result {
            Ok(Some(song)) => Status::Ready(song),
            Ok(None) => Status::Missing,
            Err(()) => Status::Failed,
        };
    }

    pub(super) fn open(&self) -> Task<Message> {
        let url = match &self.status {
            Status::Ready(song) => reqwest::Url::parse(&song.url).ok(),
            Status::Failed | Status::Missing => self.search.clone(),
            _ => None,
        };
        let Some(url) = url.filter(|url| url.domain() == Some("genius.com")) else {
            return Task::none();
        };
        Task::perform(web::open(url), |result| {
            Message::Notice(result.map(|()| String::new()))
        })
    }
}

impl Model {
    pub(super) fn sync_lyrics(&mut self, window: &chrome::Window) -> Option<Task<Message>> {
        let visible = if window.mini_layout {
            window.panels.lyrics_open()
        } else if self.fullscreen.open() {
            self.fullscreen.lyrics_open()
        } else {
            self.catalog.lyrics_open && self.dialog.is_none()
        };
        let current = self
            .player
            .queue
            .current()
            .filter(|_| visible && !self.saving.closing);
        self.lyrics.sync(&self.client, current)
    }

    pub(super) fn toggle_lyrics(&mut self) -> Task<Message> {
        self.catalog.lyrics_open = !self.catalog.lyrics_open;
        if self.catalog.lyrics_open {
            self.load_art()
        } else {
            Task::batch([self.scroll_catalog(), self.load_art()])
        }
    }
}
