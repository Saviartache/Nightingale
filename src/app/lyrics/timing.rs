use super::{Instant, Message, Model, Song, State, Status, Task};
use crate::lyrics::{Cue, timing};
use std::sync::Arc;
use uikit::task::Handle;
use uikit::widgets::media::lyrics::Action;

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

    pub(in crate::app) fn cue_at(&self, song: &Song, now: Instant) -> Cue {
        let position = self.clock.at(now);
        let mut cue = song.lyrics.at(position, self.timing.times.as_deref());
        cue.animate &= self.clock.advancing(position);
        cue
    }
}

impl Model {
    pub(in crate::app) fn lyrics_cue(&self, song: &Song) -> Cue {
        self.lyrics.cue_at(song, Instant::now())
    }

    pub(in crate::app) fn read_lyrics(&mut self, action: Action) {
        if let Status::Ready(song) = &self.lyrics.status {
            let current = self.lyrics_cue(song).current;
            self.lyrics
                .reader
                .update(action, current, song.lyrics.lines.len());
        }
    }
}
