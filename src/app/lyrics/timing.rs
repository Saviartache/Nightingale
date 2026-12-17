use super::{Instant, Message, Model, Song, State, Status, Task};
use crate::lyrics::{Cue, timing};
use std::sync::Arc;
use uikit::widgets::media::lyrics::Action;
use uikit::{Subscription, task::Handle, window};

#[derive(Default)]
pub(super) struct Timing {
    duration: Option<u64>,
    request: Option<Handle>,
    times: Option<Arc<[u64]>>,
}

impl State {
    pub(super) fn load_timing(
        &mut self,
        client: &reqwest::Client,
        duration: u64,
    ) -> Option<Task<Message>> {
        let Status::Ready(song) = &self.status else {
            return None;
        };
        if self.timing.duration.is_some_and(|old| {
            old == duration || old != 0 && duration != 0 && old.abs_diff(duration) <= 2_500
        }) {
            return None;
        }
        let ticket = self.ticket;
        let client = client.clone();
        let title = self.title.clone();
        let artist = self.artist.clone();
        let song = song.clone();
        let (task, handle) = Task::future(async move {
            let times =
                timing::lookup(&client, &title, &artist, duration, &song.lyrics.lines).await;
            Message::LyricsTiming(ticket, duration, times.map(Arc::from))
        })
        .abortable();
        self.timing = Timing {
            duration: Some(duration),
            request: Some(handle.abort_on_drop()),
            times: None,
        };
        Some(task)
    }

    pub(in crate::app) fn timed(&mut self, ticket: u64, duration: u64, times: Option<Arc<[u64]>>) {
        if ticket == self.ticket
            && self.timing.duration == Some(duration)
            && self.timing.request.take().is_some()
        {
            self.timing.times = times;
        }
    }

    pub(in crate::app) fn has_timing(&self) -> bool {
        self.timing.times.is_some()
    }
}

impl Model {
    pub(in crate::app) fn lyrics_cue(&self, song: &Song) -> Cue {
        let position = self.lyrics.clock.at(Instant::now());
        song.lyrics
            .at(position, self.lyrics.timing.times.as_deref())
    }

    pub(in crate::app) fn read_lyrics(&mut self, action: Action) {
        if let Status::Ready(song) = &self.lyrics.status {
            let current = self.lyrics_cue(song).current;
            self.lyrics
                .reader
                .update(action, current, song.lyrics.lines.len());
        }
    }

    pub(in crate::app) fn lyrics_frames(&self) -> Subscription<Message> {
        let clock = &self.lyrics.clock;
        let reader = &self.lyrics.reader;
        let following = reader.line().is_none()
            && self.lyrics.has_timing()
            && clock.advancing(clock.at(Instant::now()))
            && matches!(&self.lyrics.status, Status::Ready(song) if self.lyrics_cue(song).animate);
        if reader.animating() || following {
            return window::frames().map(|_| Message::LyricsFrame);
        }
        Subscription::none()
    }
}
