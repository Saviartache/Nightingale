mod context;
mod continuation;
mod events;
mod prefetch;
mod queue;
mod recommend;
mod sources;

#[cfg(test)]
#[path = "../../../tests/app/playback.rs"]
mod tests;

use super::persistence::Write;
use super::*;
use crate::core::PlaybackSource;
use crate::core::engine::{Control, NORMAL_SPEED, PlaybackEngine, PlaybackEvent};
use crate::platform::MediaKey;
use prefetch::Ahead;
use sources::Sources;

pub(super) struct Playback {
    pub(super) queue: Queue,
    catalog_list: Option<u64>,
    queued_only: bool,
    pub(super) position: u64,
    pub(super) duration: u64,
    pub(super) speed: u16,
    pub(super) active: bool,
    pub(super) playing: bool,
    pub(super) streaming: bool,
    pub(super) media: Option<MediaSession>,
    request: Option<iced::task::Handle>,
    revision: u64,
    recorded: bool,
    checkpoint: u64,
    retry_cached: bool,
    reconnected: bool,
    buffering: bool,
    auto_skips: u8,
    sources: Sources,
    ahead: Ahead,
    continuation: continuation::State,
}

impl Default for Playback {
    fn default() -> Self {
        Self::restore(Queue::default(), 0)
    }
}

impl Playback {
    pub(super) fn can_resume_after_login(&self, id: &str) -> bool {
        self.revision == 0
            && !self.active
            && !self.starting()
            && self.queue.current().is_some_and(|t| t.id == id)
    }

    pub(super) fn is_playing(&self) -> bool {
        self.active && self.playing && self.recorded
    }

    pub(super) fn starting(&self) -> bool {
        self.request.is_some() || self.continuation.waiting
    }

    pub(super) fn reset_position(&mut self) {
        self.position = 0;
        self.duration = self.queue.current().map_or(0, |track| track.duration_ms);
    }

    pub(super) fn restore(mut queue: Queue, position: u64) -> Self {
        if position > 0 {
            queue.mark_played();
        }
        Self {
            duration: queue.current().map_or(0, |t| t.duration_ms),
            position,
            queue,
            catalog_list: None,
            queued_only: false,
            speed: NORMAL_SPEED,
            active: false,
            playing: false,
            streaming: false,
            media: None,
            request: None,
            revision: 0,
            recorded: false,
            checkpoint: 0,
            retry_cached: false,
            reconnected: false,
            buffering: false,
            auto_skips: 0,
            sources: Sources::default(),
            ahead: Ahead::default(),
            continuation: continuation::State::default(),
        }
    }
}

impl Model {
    pub(super) fn buffering(&self) -> bool {
        let player = &self.player;
        player.active && player.streaming && player.playing && player.buffering
    }

    pub(super) fn resume_playback(&mut self) -> Task<Message> {
        let Some(track) = self.player.queue.current().cloned() else {
            return Task::none();
        };
        // Continue the existing history entry without rewriting the restored queue.
        self.player.queue.mark_played();
        self.player.checkpoint = self.player.position;
        self.player.recorded = true;
        self.open(track, false)
    }

    pub(super) fn player_action(&mut self, action: Player) -> Task<Message> {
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
            Player::Speed(speed) => {
                if let Err(error) = self.native.control(Control::Speed(speed)) {
                    return self.error(error);
                }
                self.player.speed = speed;
                self.prefetch()
            }
            Player::Mute => {
                let gain = if self.config.volume > 0.0 {
                    0.0
                } else {
                    self.config
                        .volume_before_mute
                        .unwrap_or_else(|| Config::default().volume)
                };
                self.handle_key(MediaKey::Volume(gain))
            }
        }
    }

    fn handle_key(&mut self, key: MediaKey) -> Task<Message> {
        use MediaKey::*;
        let player = &mut self.player;
        let command = match key {
            Next | Previous => return self.skip_track(key == Next),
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
                return self.start(position, false, Write::Position);
            }
            Toggle | Play | Pause if player.active => {
                player.playing = key == Play || key == Toggle && !player.playing;
                if player.playing {
                    Control::Resume
                } else {
                    Control::Pause
                }
            }
            Seek(ms) if player.duration != 0 || ms == 0 => {
                player.continuation.cancel();
                player.position = ms.min(player.duration.saturating_sub(1));
                if !player.active {
                    player.checkpoint = player.position;
                    return self.save(false);
                }
                player.buffering = player.streaming;
                Control::Seek(player.position)
            }
            Skip(delta) => {
                let target = player.position.saturating_add_signed(delta);
                return self.handle_key(Seek(target));
            }
            _ => return Task::none(),
        };
        if let Err(error) = self.native.control(command) {
            return self.error(error);
        }
        self.publish();
        match command {
            Control::Pause | Control::Seek(0) => {
                self.player.continuation.cancel();
                self.cancel_prefetch();
                self.player.checkpoint = self.player.position;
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

    pub(super) fn stop(&mut self) {
        self.player.auto_skips = 0;
        self.cancel_prefetch();
        self.interrupt();
        self.publish();
    }

    fn interrupt(&mut self) {
        self.player.continuation.cancel();
        self.interrupt_audio();
    }

    fn interrupt_audio(&mut self) {
        self.player.revision = self.player.revision.wrapping_add(1);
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

    fn start(&mut self, position: u64, online: bool, write: Write) -> Task<Message> {
        let Some(track) = self.player.queue.current().cloned() else {
            return Task::none();
        };
        self.interrupt();
        self.player.auto_skips = 0;
        self.player.queued_only = false;
        self.player.reconnected = false;
        self.player.position = position;
        self.player.duration = track.duration_ms;
        self.player.recorded = false;
        self.player.checkpoint = position;
        let task = self.open(track, online);
        Task::batch([self.persist(write), self.follow_queue(), task])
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
