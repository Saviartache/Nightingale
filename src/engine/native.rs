use super::{Control, PlaybackEngine, PlaybackEvent, PlaybackSource, worker::Worker};
use crate::{content_blocker::ContentBlocker, storage::Storage};
use iced::futures::{Stream, StreamExt, channel::mpsc};
use std::time::{Duration, Instant};
use std::{future::ready, sync::Arc, thread};
use tokio::{runtime::Handle, sync::watch};

#[derive(Clone, Debug, Default)]
pub(super) struct Request {
    pub revision: u64,
    pub source: Option<Arc<PlaybackSource>>,
    pub position: u64,
    pub seek_after: Option<Instant>,
    pub volume: f32,
    pub paused: bool,
    pub shutdown: bool,
}

impl Request {
    fn update(&mut self, command: Control) {
        match command {
            Control::Pause => self.paused = true,
            Control::Resume => self.paused = false,
            Control::Volume(value) => self.volume = volume(value),
            Control::Stop => {
                self.revision = self.revision.wrapping_add(1);
                self.source = None;
            }
            Control::Seek(position) => {
                self.revision = self.revision.wrapping_add(1);
                self.position = position;
                // Slider drags should open only the final range and audio device.
                self.seek_after = Some(Instant::now() + Duration::from_millis(75));
            }
        }
    }
}

fn volume(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

#[derive(Debug)]
pub struct NativePlaybackEngine {
    commands: watch::Sender<Request>,
    thread: Option<thread::JoinHandle<()>>,
}

impl NativePlaybackEngine {
    pub fn new(
        storage: Storage,
        client: reqwest::Client,
        blocker: ContentBlocker,
    ) -> Result<(Self, impl Stream<Item = PlaybackEvent> + Send + 'static), String> {
        let runtime = Handle::try_current().map_err(|error| error.to_string())?;
        let (commands, requests) = watch::channel(Request::default());
        let latest = requests.clone();
        let (events, receiver) = mpsc::channel(8);
        let mut worker = Worker {
            runtime,
            storage,
            client,
            blocker,
            requests,
            events,
        };
        let thread = thread::Builder::new()
            .name("nightingale-player".into())
            .spawn(move || worker.run())
            .map_err(|error| error.to_string())?;
        let engine = Self {
            commands,
            thread: Some(thread),
        };
        let filtered = receiver.filter_map(move |(revision, event)| {
            ready((latest.borrow().revision == revision).then_some(event))
        });
        Ok((engine, filtered))
    }

    fn dispatch(&self, update: impl FnOnce(&mut Request)) -> Result<(), String> {
        if self.thread.as_ref().is_none_or(|t| t.is_finished()) {
            return Err("Аудиопоток недоступен".into());
        }
        self.commands.send_modify(update);
        Ok(())
    }
}

impl PlaybackEngine for NativePlaybackEngine {
    fn play(&self, source: PlaybackSource, position_ms: u64, gain: f32) -> Result<(), String> {
        self.dispatch(move |current| {
            *current = Request {
                revision: current.revision.wrapping_add(1),
                source: Some(Arc::new(source)),
                position: position_ms,
                volume: volume(gain),
                ..Request::default()
            };
        })
    }

    fn control(&self, command: Control) -> Result<(), String> {
        self.dispatch(|current| current.update(command))
    }
}

impl Drop for NativePlaybackEngine {
    fn drop(&mut self) {
        self.commands.send_modify(|current| {
            current.update(Control::Stop);
            current.shutdown = true;
        });
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            eprintln!(r#"{{"event":"audio_worker_panicked"}}"#);
        }
    }
}
