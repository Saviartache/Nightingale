mod clock;
mod timing;

use super::{Message, Model, Task, Track, artists, chrome};
use crate::config::{DIRECT_LINK, LOCAL_LIBRARY};
use crate::lyrics::{Song, lookup, search_url};
use crate::plugins::providers::web;
use std::sync::Arc;
use std::time::Duration;
use uikit::time::Instant;
use uikit::widgets::media::lyrics::Reader;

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
    timing: timing::Timing,
    clock: clock::Clock,
    pub(super) reader: Reader,
    pub(super) status: Status,
}

pub(super) fn credits(track: &Track) -> (&str, &str) {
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
        self.timing = Default::default();
        self.clock = Default::default();
        self.reader = Reader::default();
        self.status = Status::Idle;
    }

    fn sync(
        &mut self,
        client: &reqwest::Client,
        track: Option<&Track>,
        visible: bool,
    ) -> Option<Task<Message>> {
        let Some(track) = track else {
            if !matches!(self.status, Status::Idle) {
                self.reset();
            }
            return None;
        };
        // Untagged files may use private filenames. Only look them up on request.
        let manual = track.artist.trim().is_empty()
            && matches!(track.provider.as_str(), LOCAL_LIBRARY | DIRECT_LINK);
        if manual && !visible && matches!(self.status, Status::Idle) {
            return None;
        }
        let (title, artist) = credits(track);
        if !matches!(self.status, Status::Idle)
            && self.title.as_ref() == title
            && self.artist.as_ref() == artist
        {
            return None;
        }
        let requested = visible && matches!(self.status, Status::Idle);
        self.reset();
        if manual && !requested {
            return None;
        }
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
            // Avoid requests for tracks skipped in quick succession.
            if !visible {
                tokio::time::sleep(Duration::from_millis(300)).await;
            }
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
    fn lyrics_unavailable(&self) -> bool {
        self.player.queue.current().is_none()
            || matches!(
                self.lyrics.status,
                Status::InvalidMetadata | Status::Missing
            )
    }

    pub(super) fn lyrics_enabled(&self, open: bool) -> bool {
        !self.lyrics_unavailable() && (open || !matches!(self.lyrics.status, Status::Loading(_)))
    }

    pub(super) fn sync_lyrics(&mut self, window: &mut chrome::Window) -> Option<Task<Message>> {
        let visible = if window.mini_layout {
            window.panels.lyrics_open()
        } else if self.fullscreen.open() {
            self.fullscreen.lyrics_open()
        } else {
            self.catalog.lyrics_open && self.dialog.is_none()
        };
        let current = self.player.queue.current().filter(|_| !self.saving.closing);
        if let Some(task) = self.lyrics.sync(&self.client, current, visible) {
            return Some(task);
        }
        if self.saving.closing {
            return None;
        }
        if self.lyrics_unavailable() || matches!(self.lyrics.status, Status::Idle) {
            return self.dismiss_lyrics(window);
        }
        let playing = self.player.is_playing() && !self.buffering() && !self.player.starting();
        let speed = if visible && playing {
            self.player.speed
        } else {
            0
        };
        self.lyrics
            .clock
            .sync(self.player.position, speed, Instant::now());
        if visible {
            return self.lyrics.load_timing(&self.client, self.player.duration);
        }
        None
    }

    fn dismiss_lyrics(&mut self, window: &mut chrome::Window) -> Option<Task<Message>> {
        if window.mini_layout && window.panels.lyrics_open() {
            return Some(window.toggle_panel(chrome::Panel::Queue));
        }
        if self.fullscreen.lyrics_open() {
            return Some(self.screen_action(super::fullscreen::Action::ToggleLyrics));
        }
        self.catalog.lyrics_open.then(|| self.toggle_lyrics())
    }

    pub(super) fn toggle_lyrics(&mut self) -> Task<Message> {
        if !self.catalog.lyrics_open && !self.lyrics_enabled(false) {
            return Task::none();
        }
        self.catalog.lyrics_open = !self.catalog.lyrics_open;
        if self.catalog.lyrics_open {
            self.load_art()
        } else {
            Task::batch([self.scroll_catalog(), self.load_art()])
        }
    }
}
