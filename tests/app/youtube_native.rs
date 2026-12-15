use super::*;
use crate::core::engine::PlaybackEvent;
use crate::platform::MediaKey;

// Big Buck Bunny, Blender Foundation. Opt-in, muted, temporary catalog.
const PUBLIC_VIDEO: &str = "https://www.youtube.com/watch?v=aqz-KE-bpKQ";
const SEEK_MS: u64 = 90_000;

impl Test {
    pub(super) fn probe_youtube(&mut self, message: Message) -> Task<Message> {
        let loaded = matches!(message, Message::Loaded(_, Ok(_)));
        let revision = self.app.model.as_ref().unwrap().native.revision();
        let progress =
            matches!(message, Message::Audio(r, PlaybackEvent::Position(_)) if r == revision);
        let started =
            matches!(message, Message::Audio(r, PlaybackEvent::Started(_)) if r == revision);
        let task = self.app.update(message);
        let model = self.app.model.as_mut().expect("player model");
        if let Some((true, error)) = &model.notice {
            self.youtube
                .take()
                .unwrap()
                .send(Err(error.clone()))
                .unwrap();
            return self.app.update(Message::Close);
        }
        let next = match self.stage {
            0 if loaded => {
                let track = model.providers.track_link(PUBLIC_VIDEO).unwrap();
                model.config.volume = 0.0;
                model.config.show_artwork = false;
                model.config.record_history = false;
                model.config.restore_queue = false;
                model.player.queue = Queue::restore(vec![track], 0);
                Message::Player(Player::SelectQueued(0))
            }
            1 if progress && model.player.playing && model.player.position >= 500 => {
                assert!(model.player.streaming);
                assert!(model.player.duration > SEEK_MS + 1_000);
                let seek = self
                    .app
                    .update(Message::Player(Player::Key(MediaKey::Seek(SEEK_MS))));
                let model = self.app.model.as_ref().unwrap();
                assert_eq!(model.native.revision(), revision.wrapping_add(1));
                self.stage = 2;
                return Task::batch([task, seek]);
            }
            2 if started => {
                assert_eq!(model.player.position, SEEK_MS);
                self.stage = 3;
                return task;
            }
            3 if progress && model.player.position >= SEEK_MS + 500 => {
                let pause = self
                    .app
                    .update(Message::Player(Player::Key(MediaKey::Pause)));
                let player = &self.app.model.as_ref().unwrap().player;
                assert!(player.active && !player.playing);
                self.stage = 4;
                let resume = Task::perform(tokio::time::sleep(Duration::from_millis(400)), |_| {
                    Message::Player(Player::Key(MediaKey::Play))
                });
                return Task::batch([task, pause, resume]);
            }
            4 if progress && model.player.playing && model.player.position >= SEEK_MS + 1_000 => {
                self.youtube.take().unwrap().send(Ok(())).unwrap();
                println!("Native YouTube playback, 90 s seek, pause and resume verified");
                Message::Close
            }
            _ => return task,
        };
        self.stage += 1;
        Task::batch([task, self.app.update(next)])
    }
}
