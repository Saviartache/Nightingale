use super::*;
use crate::core::queue::Repeat;

const MAX_AUTO_SKIPS: u8 = 2;

impl Model {
    pub(in crate::app) fn audio(&mut self, revision: u64, event: PlaybackEvent) -> Task<Message> {
        if !self.player.active || self.native.revision() != revision {
            return Task::none();
        }
        match event {
            PlaybackEvent::Position(ms) => {
                let previous = std::mem::replace(&mut self.player.position, ms);
                let next = self.approaching_end(previous);
                if ms.abs_diff(self.player.checkpoint) >= 15_000 {
                    self.player.checkpoint = ms;
                    return Task::batch([next, self.save(false)]);
                }
                next
            }
            PlaybackEvent::Started(duration) => {
                self.player.buffering = false;
                self.player.auto_skips = 0;
                self.player.queue.mark_played();
                if duration != 0 {
                    self.player.duration = duration;
                }
                self.publish();
                Task::batch([self.record(), self.prefetch()])
            }
            PlaybackEvent::Buffering(waiting) => {
                self.player.buffering = waiting;
                Task::none()
            }
            PlaybackEvent::OutputUnavailable => {
                self.stop();
                self.save(false)
            }
            PlaybackEvent::Failed(error) => self.failed(error, false),
            PlaybackEvent::Interrupted => {
                self.failed("Соединение с источником прервано".into(), true)
            }
            PlaybackEvent::Ended => {
                let before = self.player.queue.tracks.len();
                if self.config.auto_advance && self.player.playing && self.step_queue(true, true) {
                    // The worker has drained the previous source. Keep its device for handoff.
                    self.player.active = false;
                    let next = self.start(0, false, Write::step(&self.player.queue, before));
                    if self.player.queue.repeat != Repeat::One {
                        self.player.auto_skips = MAX_AUTO_SKIPS;
                    }
                    return next;
                }
                self.player.queue.mark_played();
                self.finish_track()
            }
        }
    }

    pub(super) fn unavailable(&mut self, error: String) -> Task<Message> {
        let remaining = std::mem::take(&mut self.player.auto_skips);
        if remaining == 0
            || !self.config.auto_advance
            || self.player.queue.repeat == Repeat::One
            || !self.can_skip(true)
        {
            return self.error(error);
        }
        let before = self.player.queue.tracks.len();
        if !self.step_queue(true, false) {
            return self.error(error);
        }
        self.notify(Ok(format!("Трек пропущен · {error}")));
        let next = self.start(0, false, Write::step(&self.player.queue, before));
        self.player.auto_skips = remaining - 1;
        next
    }

    fn failed(&mut self, error: String, interrupted: bool) -> Task<Message> {
        if let Some(track) = self.player.queue.current() {
            self.player.sources.forget(track);
            let reconnect = interrupted
                && self.player.streaming
                && track.provider == "youtube"
                && !self.player.reconnected;
            if self.player.playing && (self.player.retry_cached || reconnect) {
                let track = track.clone();
                self.player.reconnected = true;
                self.interrupt();
                self.cancel_prefetch();
                return self.open(track, true);
            }
        }
        self.stop();
        self.error(error)
    }

    fn record(&mut self) -> Task<Message> {
        if self.player.recorded {
            return Task::none();
        }
        let Some(track) = self.player.queue.current() else {
            return Task::none();
        };
        self.player.recorded = true;
        if !self.config.record_history {
            return Task::none();
        }
        let db = self.db.clone();
        let track = self.providers.bookmark(track);
        Task::perform(
            async move { db.record_playback(track).await },
            Message::HistoryChanged,
        )
    }
}
