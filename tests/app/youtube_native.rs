use super::*;
use crate::platform::MediaKey;

// Big Buck Bunny, Blender Foundation. Opt-in, muted, temporary catalog.
const PUBLIC_VIDEO: &str = "https://www.youtube.com/watch?v=aqz-KE-bpKQ";

impl Test {
    pub(super) fn probe_youtube(&mut self, message: Message) -> Task<Message> {
        let loaded = matches!(message, Message::Loaded(_, Ok(_)));
        let progress = matches!(message, Message::Audio(_, _));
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
                Message::Player(Player::Key(MediaKey::Seek(10_000)))
            }
            2 if progress && model.player.position >= 10_500 => {
                Message::Player(Player::Key(MediaKey::Pause))
            }
            3 if !model.player.playing => {
                assert!(!model.player.playing);
                self.youtube.take().unwrap().send(Ok(())).unwrap();
                println!("Native YouTube playback, progress, seek and pause verified");
                Message::Close
            }
            _ => return task,
        };
        self.stage += 1;
        Task::batch([task, self.app.update(next)])
    }
}
