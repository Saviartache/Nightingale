use super::*;
use crate::core::queue::Repeat;
use std::time::Duration;

pub(super) const SEARCH_MS: u64 = 30_000;
const MAX_ADDED: usize = 200;

#[derive(Default)]
pub(super) struct State {
    pub(super) ticket: u64,
    task: Option<uikit::task::Handle>,
    pub(super) waiting: bool,
    tried: bool,
    pub(super) added: usize,
}

impl State {
    pub(super) fn cancel(&mut self) {
        self.task = None;
        self.waiting = false;
        self.tried = false;
    }
}

impl Playback {
    pub(in crate::app) fn searching(&self) -> bool {
        self.continuation.task.is_some()
    }
}

impl Model {
    pub(in crate::app) fn refresh_suggestions(&mut self) -> Task<Message> {
        self.player.continuation.cancel();
        self.prefetch()
    }

    fn can_continue(&self) -> bool {
        let player = &self.player;
        self.config.smart_queue
            && self.config.auto_advance
            && player.queue.repeat == Repeat::Off
            && player.continuation.added < MAX_ADDED
            && (player.continuation.waiting || player.is_playing())
            && player.queue.current().is_some()
            && queue::upcoming(&player.queue, &self.providers).is_none()
    }

    pub(super) fn plan_continuation(&mut self, ended: bool) -> Task<Message> {
        if !self.can_continue() {
            if self.player.searching() {
                self.player.continuation.cancel();
            }
            return Task::none();
        }
        let player = &self.player;
        if player.continuation.tried || !ended && player.time_left(player.position) > SEARCH_MS {
            return Task::none();
        }
        let work = recommend::find(
            self.db.clone(),
            self.providers.clone(),
            recommend::Seed::new(&player.queue),
            self.config.search_artists,
        );
        let state = &mut self.player.continuation;
        state.ticket = state.ticket.wrapping_add(1);
        state.tried = true;
        let ticket = state.ticket;
        let (task, handle) = Task::future(async move {
            let result = tokio::time::timeout(Duration::from_secs(12), work)
                .await
                .unwrap_or_else(|_| Err("Истекло время подбора музыки".into()));
            Message::Suggested(ticket, result)
        })
        .abortable();
        state.task = Some(handle.abort_on_drop());
        task
    }

    pub(super) fn finish_track(&mut self) -> Task<Message> {
        let search = self.plan_continuation(true);
        self.player.position = 0;
        if self.player.searching() {
            // Next can arrive before the decoder drains. Keep the same lookup alive.
            self.cancel_prefetch();
            self.interrupt_audio();
            self.player.continuation.waiting = true;
            self.publish();
        } else {
            self.stop();
        }
        Task::batch([search, self.save(false)])
    }

    pub(in crate::app) fn suggested(
        &mut self,
        ticket: u64,
        result: Result<Vec<Track>, String>,
    ) -> Task<Message> {
        if ticket != self.player.continuation.ticket || !self.player.searching() {
            return Task::none();
        }
        let valid = self.can_continue();
        let state = &mut self.player.continuation;
        state.task = None;
        let waiting = std::mem::take(&mut state.waiting);
        if !valid {
            return Task::none();
        }
        let tracks = match result {
            Ok(tracks) => tracks,
            Err(error) => return self.error(error),
        };
        let queue = &mut self.player.queue;
        let (queue, provider, visible) = match &mut queue.context {
            Some(context) => (
                &mut context.list,
                context.provider.as_deref(),
                Some(queue.tracks.as_slice()),
            ),
            None => (queue, None, None),
        };
        let before = queue.tracks.len();
        for track in tracks
            .into_iter()
            .filter(|t| provider.is_none_or(|id| id == t.provider))
            .filter(queue::available(&self.providers))
        {
            // A request may have been added after the recommendation snapshot.
            if queue
                .tracks
                .iter()
                .chain(visible.unwrap_or_default())
                .any(|entry| entry.id == track.id)
            {
                continue;
            }
            queue.push_row(track);
            if queue.tracks.len() - before == MAX_ADDED - state.added {
                break;
            }
        }
        let count = queue.tracks.len() - before;
        if count == 0 {
            return Task::none();
        }
        state.added += count;
        let write = if visible.is_some() {
            Write::Full
        } else {
            Write::Append(count)
        };
        if waiting && self.step_queue(true, true) {
            return self.start(0, false, write);
        }
        Task::batch([self.persist(write), self.prefetch(), self.load_art()])
    }
}
