use super::*;
use crate::core::PlaybackSource;
use crate::engine::{Control, PlaybackEngine, PlaybackEvent};
use crate::platform::MediaKey;

impl Model {
    pub(super) fn player_action(&mut self, action: Player) -> Task<Message> {
        match action {
            Player::Play(i) => {
                let replace = self.catalog.page != Page::Queue;
                if replace {
                    let mut queue = Queue::restore(self.catalog.tracks.clone(), i);
                    queue.repeat = self.player.queue.repeat;
                    if self.player.queue.shuffle {
                        queue.toggle_shuffle();
                    }
                    self.player.queue = queue;
                }
                if self.player.queue.select(i) {
                    return self.start(0, false, replace);
                }
            }
            Player::Append(i) => {
                if let Some(track) = self.rows().get(i).cloned() {
                    self.player.queue.push(track);
                    self.notify(Ok("Добавлено в очередь".into()));
                    return self.save(true);
                }
            }
            Player::Remove(i) => {
                if i == self.player.queue.index {
                    self.stop();
                    self.player.position = 0;
                    self.player.duration = 0;
                }
                self.player.queue.remove(i);
                return Task::batch([self.save(true), self.load_art()]);
            }
            Player::Switch(online) => return self.start(self.player.position, online, false),
            Player::Repeat => self.player.queue.cycle_repeat(),
            Player::Key(key) => return self.handle_key(key),
        }
        Task::none()
    }

    fn handle_key(&mut self, key: MediaKey) -> Task<Message> {
        use MediaKey::*;
        let player = &mut self.player;
        let command = match key {
            Next | Previous => {
                let changed = if key == Next {
                    player.queue.advance(false)
                } else {
                    player.queue.previous()
                };
                if changed {
                    return self.start(0, false, false);
                }
                return Task::none();
            }
            Stop => {
                self.stop();
                self.player.position = 0;
                return self.save(false);
            }
            Shuffle(value) => {
                if value != player.queue.shuffle {
                    player.queue.toggle_shuffle();
                }
                self.publish();
                return Task::none();
            }
            Volume(gain) => {
                self.config.volume = gain.clamp(0.0, 1.0);
                Control::Volume(self.config.volume)
            }
            Toggle | Play if !player.active => {
                let position = player.position;
                return self.start(position, false, false);
            }
            Toggle | Play | Pause if player.active => {
                player.playing = key == Play || key == Toggle && !player.playing;
                if player.playing {
                    Control::Resume
                } else {
                    Control::Pause
                }
            }
            Seek(ms) if player.duration != 0 => {
                player.position = ms.min(player.duration.saturating_sub(1));
                if !player.active {
                    return self.save(false);
                }
                Control::Seek(player.position)
            }
            Skip(delta) => {
                let target = player.position.saturating_add_signed(delta);
                return self.handle_key(Seek(target));
            }
            _ => return Task::none(),
        };
        if let Err(error) = self.native.control(command) {
            self.notify(Err(error));
        }
        self.publish();
        if command == Control::Pause {
            return self.save(false);
        }
        Task::none()
    }

    pub(super) fn stop(&mut self) {
        self.player.revision += 1;
        self.player.active = false;
        self.player.playing = false;
        if let Err(error) = self.native.control(Control::Stop) {
            self.notify(Err(error));
        }
        if let Some(request) = self.player.request.take() {
            request.abort();
        }
        self.publish();
    }

    fn start(&mut self, position: u64, online: bool, rewrite: bool) -> Task<Message> {
        let Some(track) = self.player.queue.current().cloned() else {
            return Task::none();
        };
        self.stop();
        self.player.position = position;
        self.player.duration = track.duration_ms;
        self.player.recorded = false;
        self.player.checkpoint = position;
        let revision = self.player.revision;
        let providers = self.providers.clone();
        let (task, handle) = Task::perform(
            async move { providers.resolve(track, online).await },
            move |r| Message::Resolved(revision, r),
        )
        .abortable();
        self.player.request = Some(handle);
        Task::batch([self.save(rewrite), self.load_art(), task])
    }

    pub(super) fn resolved(
        &mut self,
        revision: u64,
        result: Result<PlaybackSource, String>,
    ) -> Task<Message> {
        if revision != self.player.revision {
            return Task::none();
        }
        self.player.request = None;
        let result = result.and_then(|source| {
            self.native
                .play(source, self.player.position, self.config.volume)?;
            self.player.active = true;
            self.player.playing = true;
            Ok(())
        });
        if let Err(error) = result {
            self.notify(Err(error));
        }
        Task::none()
    }

    pub(super) fn audio(&mut self, event: PlaybackEvent) -> Task<Message> {
        if !self.player.active {
            return Task::none();
        }
        match event {
            PlaybackEvent::Position(ms) => {
                self.player.position = ms;
                if ms.abs_diff(self.player.checkpoint) >= 15_000 {
                    self.player.checkpoint = ms;
                    return self.save(false);
                }
            }
            PlaybackEvent::Started(duration) => {
                if duration != 0 {
                    self.player.duration = duration;
                }
                self.publish();
                if !self.player.recorded
                    && let Some(track) = self.player.queue.current()
                {
                    self.player.recorded = true;
                    let db = self.db.clone();
                    let track = self.providers.bookmark(track);
                    return Task::perform(
                        async move {
                            if db.get(track.id.clone()).await?.is_none() {
                                db.upsert(track.clone()).await?;
                            }
                            db.record(track.id).await.map(|_| String::new())
                        },
                        Message::Notice,
                    );
                }
            }
            PlaybackEvent::Failed(error) => {
                self.stop();
                self.notify(Err(error));
            }
            PlaybackEvent::Ended => {
                if self.player.queue.advance(true) {
                    return self.start(0, false, false);
                }
                self.stop();
                self.player.position = 0;
                return self.save(false);
            }
        }
        Task::none()
    }

    pub(super) fn publish(&mut self) {
        let player = &mut self.player;
        if let Some(media) = player.media.as_mut()
            && let Err(error) = media.publish(
                player.queue.current().filter(|_| player.active),
                player.playing,
                player.position,
                self.config.volume,
                player.queue.shuffle,
            )
        {
            player.media = None;
            self.notify(Err(error));
        }
    }
}
