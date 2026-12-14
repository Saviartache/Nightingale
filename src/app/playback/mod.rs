mod events;
mod prefetch;
mod queue;
mod sources;
#[cfg(feature = "youtube")]
mod web;

#[cfg(test)]
#[path = "../../../tests/app/playback.rs"]
mod tests;

use super::*;
use crate::core::PlaybackSource;
use crate::core::engine::{Control, PlaybackEngine, PlaybackEvent};
use crate::platform::MediaKey;
use prefetch::Ahead;
use sources::Sources;

#[derive(Default)]
pub(super) struct Playback {
    pub(super) queue: Queue,
    pub(super) position: u64,
    pub(super) duration: u64,
    pub(super) active: bool,
    pub(super) playing: bool,
    pub(super) streaming: bool,
    pub(super) media: Option<MediaSession>,
    #[cfg(feature = "youtube")]
    web: Option<web::Bridge>,
    request: Option<iced::task::Handle>,
    revision: u64,
    recorded: bool,
    checkpoint: u64,
    retry_cached: bool,
    sources: Sources,
    ahead: Ahead,
}

impl Playback {
    pub(super) fn in_browser(&self) -> bool {
        #[cfg(feature = "youtube")]
        return self.web.is_some();
        #[cfg(not(feature = "youtube"))]
        false
    }

    pub(super) fn starting(&self) -> bool {
        self.request.is_some()
    }

    pub(super) fn reset_position(&mut self) {
        self.position = 0;
        self.duration = self.queue.current().map_or(0, |track| track.duration_ms);
    }

    pub(super) fn restore(queue: Queue, position: u64) -> Self {
        Self {
            duration: queue.current().map_or(0, |t| t.duration_ms),
            position,
            queue,
            ..Self::default()
        }
    }
}

impl Model {
    pub(super) fn player_action(&mut self, action: Player) -> Task<Message> {
        match action {
            Player::Play(i) => {
                if i >= self.rows().len() {
                    return Task::none();
                }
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
                    return self.start(0, false, replace || self.player.queue.shuffle);
                }
            }
            Player::SelectQueued(index) => {
                if self.player.queue.select(index) {
                    return self.start(0, false, self.player.queue.shuffle);
                }
            }
            Player::Append(i) => return self.enqueue_track(i, false),
            Player::Next(i) => return self.enqueue_track(i, true),
            Player::Clear => return self.clear_queue(),
            Player::Remove(i) => return self.remove_queued(i),
            Player::Switch(online) => {
                let recorded = self.player.active && self.player.recorded;
                let task = self.start(self.player.position, online, false);
                self.player.recorded = recorded;
                return task;
            }
            Player::Repeat => {
                self.player.queue.cycle_repeat();
                return self.prefetch();
            }
            Player::Key(key) => return self.handle_key(key),
            Player::Mute => {
                let gain = if self.config.volume > 0.0 {
                    0.0
                } else {
                    self.config
                        .volume_before_mute
                        .unwrap_or_else(|| Config::default().volume)
                };
                return self.handle_key(MediaKey::Volume(gain));
            }
        }
        Task::none()
    }

    fn handle_key(&mut self, key: MediaKey) -> Task<Message> {
        use MediaKey::*;
        let player = &mut self.player;
        let command = match key {
            Next | Previous => {
                if self.step_queue(key == Next, false) {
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
                if value == player.queue.shuffle {
                    return Task::none();
                }
                player.queue.toggle_shuffle();
                self.publish();
                return Task::batch([self.save(true), self.prefetch(), self.follow_queue()]);
            }
            Volume(gain) if gain.is_finite() => {
                if gain > 0.0 {
                    self.config.volume_before_mute = None;
                } else if self.config.volume > 0.0 {
                    self.config.volume_before_mute = Some(self.config.volume);
                }
                self.config.volume = gain.clamp(0.0, 1.0);
                Control::Volume(self.config.volume)
            }
            Pause | Toggle if player.starting() => {
                self.stop();
                return self.save(false);
            }
            Play if player.starting() => return Task::none(),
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
        if let Err(error) = self.control(command) {
            if self.player.in_browser() {
                self.stop();
            }
            return self.error(error);
        }
        self.publish();
        match command {
            Control::Pause => {
                self.cancel_prefetch();
                self.save(false)
            }
            Control::Seek(_) => {
                self.cancel_prefetch();
                Task::none()
            }
            Control::Resume => self.prefetch(),
            _ => Task::none(),
        }
    }

    fn control(&self, command: Control) -> Result<(), String> {
        #[cfg(feature = "youtube")]
        if let Some(web) = &self.player.web {
            return web.player.control(command);
        }
        self.native.control(command)
    }

    pub(super) fn stop(&mut self) {
        self.cancel_prefetch();
        self.interrupt();
        self.publish();
    }

    fn interrupt(&mut self) {
        self.player.revision = self.player.revision.wrapping_add(1);
        #[cfg(feature = "youtube")]
        if self.player.web.take().is_some() {
            self.player.active = false;
        }
        if self.player.active
            && let Err(error) = self.native.control(Control::Stop)
        {
            self.notify(Err(error));
        }
        self.player.active = false;
        self.player.streaming = false;
        self.player.playing = false;
        if let Some(request) = self.player.request.take() {
            request.abort();
        }
    }

    fn start(&mut self, position: u64, online: bool, rewrite: bool) -> Task<Message> {
        let Some(track) = self.player.queue.current().cloned() else {
            return Task::none();
        };
        #[cfg(feature = "youtube")]
        let reuse = if self.can_embed(&track) && (online || track.local_path.is_none()) {
            self.player.web.take()
        } else {
            None
        };
        #[cfg(feature = "youtube")]
        if reuse.is_some() {
            self.player.active = false;
        }
        self.interrupt();
        self.player.position = position;
        self.player.duration = track.duration_ms;
        self.player.recorded = false;
        self.player.checkpoint = position;
        #[cfg(feature = "youtube")]
        if let Some(bridge) = reuse {
            let task = self.play_web(&track, Some(bridge));
            return Task::batch([self.save(rewrite), self.follow_queue(), task]);
        }
        let task = self.open(track, online);
        Task::batch([self.save(rewrite), self.follow_queue(), task])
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
