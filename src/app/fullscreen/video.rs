mod decoder;
mod installer;

use super::{Action, Arc, Message, Model, Task};
use crate::app::Playback;
use crate::plugins::providers::video;
use futures::{SinkExt, channel::mpsc};
use iced::widget::image::Handle;
use std::time::{Duration, Instant};
use tokio::sync::watch;

#[derive(Default)]
pub(in crate::app) struct Video {
    session: Option<Session>,
    pub(in crate::app) frame: Option<Handle>,
}

struct Session {
    ticket: Arc<()>,
    clock: watch::Sender<Clock>,
    _cancel: iced::task::Handle,
}

#[derive(Clone, Copy)]
struct Clock {
    position: u64,
    playing: bool,
    at: Instant,
}

impl Clock {
    fn new(player: &Playback) -> Self {
        Self {
            position: player.position,
            playing: player.playing,
            at: Instant::now(),
        }
    }

    fn now(self) -> u64 {
        // Avoid running ahead of the audio device during buffering.
        let elapsed = if self.playing {
            self.at.elapsed().as_millis().min(300) as u64
        } else {
            0
        };
        self.position.saturating_add(elapsed)
    }
}

impl Video {
    pub(in crate::app) fn enabled(&self) -> bool {
        self.session.is_some()
    }

    pub(super) fn receive(
        &mut self,
        ticket: Arc<()>,
        frame: Result<Handle, String>,
    ) -> Result<(), String> {
        if self
            .session
            .as_ref()
            .is_some_and(|s| Arc::ptr_eq(&s.ticket, &ticket))
        {
            match frame {
                Ok(frame) => self.frame = Some(frame),
                Err(error) => {
                    *self = Self::default();
                    return Err(error);
                }
            }
        }
        Ok(())
    }
}

impl Model {
    pub(in crate::app) fn video_available(&self) -> bool {
        self.player.queue.current().is_some_and(|track| {
            track.provider == "youtube" && self.providers.find(&track.provider).is_some()
        })
    }

    pub(super) fn toggle_video(&mut self) -> Task<Message> {
        if self.fullscreen.video.enabled() || !self.video_available() {
            self.fullscreen.video = Video::default();
            return Task::none();
        }
        self.notice = None;
        self.start_video()
    }

    pub(super) fn sync_video(&mut self) -> Task<Message> {
        let Some(session) = &self.fullscreen.video.session else {
            return Task::none();
        };
        if !self.video_available() {
            self.fullscreen.video = Video::default();
            return Task::none();
        }
        let previous = *session.clock.borrow();
        let now = Clock::new(&self.player);
        if now.position < previous.position || now.position - previous.position > 1500 {
            return self.start_video();
        }
        if previous.playing != now.playing || previous.position != now.position {
            session.clock.send_replace(now);
        }
        Task::none()
    }

    fn start_video(&mut self) -> Task<Message> {
        let Some(track) = self.player.queue.current().cloned() else {
            return Task::none();
        };
        let client = self.client.clone();
        let filters = self.filters.clone();
        let storage = self.storage.clone();
        let automatic = self.config.auto_ffmpeg;
        let (clock, rx) = watch::channel(Clock::new(&self.player));
        let frames = iced::stream::try_channel(1, async move |output| {
            tokio::time::sleep(Duration::from_millis(150)).await;
            let url = video::source(&client, &track).await?;
            if filters.blocked("youtube", url.as_str(), url.as_str(), "media") {
                return Err("Видеопоток заблокирован фильтром".into());
            }
            let program = installer::resolve(storage, &client, automatic).await?;
            let response = crate::network::get(client.get(url))
                .await
                .map_err(|_| "Не удалось подключиться к видеопотоку")?;
            if !response.status().is_success() {
                return Err(format!("Видео недоступно · HTTP {}", response.status()));
            }
            decoder::play(program.verified().await?, response, rx, output).await
        });
        let ticket = Arc::new(());
        let stamp = ticket.clone();
        let (task, cancel) = Task::run(frames, move |frame| {
            Message::Screen(Action::Frame(stamp.clone(), frame))
        })
        .abortable();
        self.fullscreen.video = Video {
            frame: None,
            session: Some(Session {
                ticket,
                clock,
                _cancel: cancel.abort_on_drop(),
            }),
        };
        task
    }
}

async fn present(
    rx: &mut watch::Receiver<Clock>,
    output: &mut mpsc::Sender<Handle>,
    target: u64,
    pixels: Vec<u8>,
) -> Result<(), String> {
    loop {
        let clock = *rx.borrow_and_update();
        let now = clock.now();
        if target <= now {
            if now - target < 80 {
                output
                    .send(Handle::from_rgba(decoder::WIDTH, decoder::HEIGHT, pixels))
                    .await
                    .map_err(|_| "Просмотр завершён")?;
            }
            return Ok(());
        }
        let wait = target - now;
        tokio::select! {
            result = rx.changed() => result.map_err(|_| "Просмотр завершён")?,
            _ = tokio::time::sleep(Duration::from_millis(wait)), if clock.playing && now - clock.position < 300 => {}
        }
    }
}
