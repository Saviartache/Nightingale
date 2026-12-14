use super::*;
use crate::plugins::providers::embed::{self, Event};

const CLICK_PLAY: &str = "Нажмите ▶ в открытой вкладке YouTube";

pub(super) struct Bridge {
    pub(super) player: embed::Player,
    session: u64,
}

impl Model {
    pub(super) fn can_embed(&self, track: &Track) -> bool {
        self.config.youtube_player
            && track.provider == "youtube"
            && self.providers.can_stream(track)
    }

    pub(super) fn play_web(&mut self, track: &Track, reuse: Option<Bridge>) -> Task<Message> {
        self.cancel_prefetch();
        let position = self.player.position;
        let volume = self.config.volume;
        let (bridge, task) = if let Some(mut bridge) = reuse {
            if let Err(error) = bridge.player.load(track, position, volume) {
                return self.error(error);
            }
            (bridge, Task::none())
        } else {
            let session = self.player.revision;
            let (player, events) = match embed::launch(track, position, volume) {
                Ok(pair) => pair,
                Err(error) => return self.error(error),
            };
            let task = Task::run(events, move |(generation, event)| {
                Message::Web(session, generation, event)
            });
            (Bridge { player, session }, task)
        };
        self.player.web = Some(bridge);
        self.player.active = true;
        self.player.streaming = true;
        self.player.playing = true;
        self.player.retry_cached = false;
        self.publish();
        task
    }

    pub(in crate::app) fn web_event(
        &mut self,
        session: u64,
        generation: u64,
        event: Event,
    ) -> Task<Message> {
        let Some(bridge) = &self.player.web else {
            return Task::none();
        };
        if bridge.session != session || bridge.player.generation() != generation {
            return Task::none();
        }
        match event {
            Event::Audio(event) => self.playback_event(event),
            Event::Playing(true) => {
                if matches!(&self.notice, Some((false, text)) if text == CLICK_PLAY) {
                    self.notice = None;
                }
                self.player.playing = true;
                self.publish();
                self.prefetch()
            }
            Event::Playing(false) | Event::Blocked => {
                if matches!(event, Event::Blocked) {
                    self.notify(Ok(CLICK_PLAY.into()));
                }
                self.player.playing = false;
                self.cancel_prefetch();
                self.publish();
                self.save(false)
            }
        }
    }
}
