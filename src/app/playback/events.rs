use super::*;

impl Model {
    pub(in crate::app) fn audio(&mut self, revision: u64, event: PlaybackEvent) -> Task<Message> {
        if !self.player.active || self.player.in_browser() || self.native.revision() != revision {
            return Task::none();
        }
        self.playback_event(event)
    }

    pub(super) fn playback_event(&mut self, event: PlaybackEvent) -> Task<Message> {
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
                if duration != 0 {
                    self.player.duration = duration;
                }
                self.publish();
                Task::batch([self.record(), self.prefetch()])
            }
            PlaybackEvent::Failed(error) => self.failed(error),
            PlaybackEvent::Ended => {
                if self.config.auto_advance && self.player.playing && self.step_queue(true, true) {
                    // The worker has drained the previous source. Keep its device for handoff.
                    self.player.active = false;
                    return self.start(0, false, false);
                }
                self.stop();
                self.player.position = 0;
                self.save(false)
            }
        }
    }

    fn failed(&mut self, error: String) -> Task<Message> {
        if let Some(track) = self.player.queue.current() {
            self.player.sources.forget(track);
            if self.player.retry_cached && self.player.playing {
                let track = track.clone();
                self.interrupt();
                self.cancel_prefetch();
                return self.open(track, false);
            }
            #[cfg(feature = "youtube")]
            if self.player.playing
                && self.player.streaming
                && !self.player.in_browser()
                && self.can_embed(track)
            {
                let track = track.clone();
                self.interrupt();
                return self.play_web(&track, None);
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
            Message::Recorded,
        )
    }
}
