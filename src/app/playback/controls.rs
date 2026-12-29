use super::*;

impl Model {
    pub(in crate::app) fn player_action(&mut self, action: Player) -> Task<Message> {
        match action {
            Player::Play(i) if self.catalog.page != Page::Queue => self.play_catalog_track(i),
            Player::Play(i) | Player::SelectQueued(i) => self.play_queued(i),
            Player::Append(i) => self.enqueue_track(i, false),
            Player::AppendAlbum => self.enqueue_album(),
            Player::Next(i) => self.enqueue_track(i, true),
            Player::Clear => self.clear_queue(),
            Player::Remove(i) => self.remove_queued(i),
            Player::Switch(online) => {
                let recorded = self.player.active && self.player.recorded;
                let task = self.start(self.player.position, online, Write::Position);
                self.player.recorded = recorded;
                task
            }
            Player::Repeat => {
                self.player.queue.cycle_repeat();
                self.prefetch()
            }
            Player::Key(key) => self.handle_key(key),
            Player::Speed(speed) => self.set_speed(speed),
            Player::Mute => self.set_volume(self.muted_gain()),
        }
    }

    pub(super) fn handle_key(&mut self, key: MediaKey) -> Task<Message> {
        match key {
            MediaKey::Next | MediaKey::Previous => self.skip_track(key == MediaKey::Next),
            MediaKey::Stop => {
                self.stop();
                self.player.position = 0;
                self.save(false)
            }
            MediaKey::Shuffle(value) if value != self.player.queue.shuffle => {
                self.player.queue.toggle_shuffle();
                self.publish();
                Task::batch([self.save(true), self.prefetch(), self.follow_queue()])
            }
            MediaKey::Shuffle(_) => Task::none(),
            MediaKey::Volume(gain) => self.set_volume(gain),
            MediaKey::Play | MediaKey::Pause | MediaKey::Toggle => self.set_playing(key),
            MediaKey::Seek(ms) => self.seek(ms),
            MediaKey::Skip(delta) => self.seek(self.player.position.saturating_add_signed(delta)),
        }
    }

    fn set_speed(&mut self, speed: u16) -> Task<Message> {
        if let Err(error) = self.native.control(Control::Speed(speed)) {
            return self.error(error);
        }
        self.player.speed = speed;
        self.prefetch()
    }

    fn muted_gain(&self) -> f32 {
        if self.config.volume > 0.0 {
            return 0.0;
        }
        self.config
            .volume_before_mute
            .unwrap_or_else(|| Config::default().volume)
    }

    fn set_volume(&mut self, gain: f32) -> Task<Message> {
        if !gain.is_finite() {
            return Task::none();
        }
        if gain > 0.0 {
            self.config.volume_before_mute = None;
        } else if self.config.volume > 0.0 {
            self.config.volume_before_mute = Some(self.config.volume);
        }
        self.config.volume = gain.clamp(0.0, 1.0);
        if let Err(error) = self.native.control(Control::Volume(self.config.volume)) {
            return self.error(error);
        }
        self.publish();
        Task::none()
    }

    pub(in crate::app) fn play_current(&mut self) -> Task<Message> {
        self.set_playing(MediaKey::Play)
    }

    fn set_playing(&mut self, key: MediaKey) -> Task<Message> {
        if self.player.starting() {
            if key == MediaKey::Play {
                return Task::none();
            }
            self.stop();
            return self.save(false);
        }
        if !self.player.active {
            if key == MediaKey::Pause {
                return Task::none();
            }
            return self.start(self.player.position, false, Write::Position);
        }
        let playing = key == MediaKey::Play || key == MediaKey::Toggle && !self.player.playing;
        self.player.playing = playing;
        let command = if playing {
            Control::Resume
        } else {
            Control::Pause
        };
        if let Err(error) = self.native.control(command) {
            return self.error(error);
        }
        self.publish();
        if playing {
            self.prefetch()
        } else {
            self.rest()
        }
    }

    fn seek(&mut self, target: u64) -> Task<Message> {
        let player = &mut self.player;
        if player.duration == 0 && target != 0 {
            return Task::none();
        }
        player.continuation.cancel();
        player.position = target.min(player.duration.saturating_sub(1));
        if !player.active {
            player.checkpoint = player.position;
            return self.save(false);
        }
        player.buffering = player.streaming;
        let position = player.position;
        if let Err(error) = self.native.control(Control::Seek(position)) {
            return self.error(error);
        }
        self.publish();
        if position == 0 {
            return self.rest();
        }
        self.cancel_prefetch();
        Task::none()
    }

    fn rest(&mut self) -> Task<Message> {
        self.player.continuation.cancel();
        self.cancel_prefetch();
        self.player.checkpoint = self.player.position;
        self.save(false)
    }
}
