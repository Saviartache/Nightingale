use super::{
    Control, LocalMedia, PlaybackEngine, PlaybackEvent, PlaybackSource, Preview, Signal,
    http::{Remote, Session},
    segments,
    worker::{Interrupt, Worker},
};
use crate::core::equalizer::Curve;
use crate::network::Filters;
use futures::{Stream, StreamExt, channel::mpsc};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};
use std::{future::ready, sync::Arc, thread};
use tokio::{runtime::Handle, sync::watch};

#[derive(Clone, Debug)]
pub(super) struct Request {
    pub revision: u64,
    pub source: Option<Arc<PlaybackSource>>,
    pub http: Session,
    pub signal: Arc<Signal>,
    #[cfg(feature = "desktop")]
    pub levels: super::Levels,
    pub duration_hint: u64,
    pub position: u64,
    pub seek_after: Option<Instant>,
    pub volume: f32,
    pub speed: u16,
    pub equalizer: Curve,
    pub paused: bool,
    pub shutdown: bool,
}

impl Default for Request {
    fn default() -> Self {
        Self {
            revision: 0,
            source: None,
            http: Session::default(),
            signal: Arc::default(),
            #[cfg(feature = "desktop")]
            levels: super::Levels::default(),
            duration_hint: 0,
            position: 0,
            seek_after: None,
            volume: 0.0,
            speed: super::NORMAL_SPEED,
            equalizer: Curve::default(),
            paused: false,
            shutdown: false,
        }
    }
}

impl Request {
    pub(super) fn update(&mut self, command: Control) {
        #[cfg(feature = "desktop")]
        match command {
            Control::Pause | Control::Stop => self.levels.suspend(),
            Control::Resume if self.paused => self.levels.resume(),
            Control::Seek(_) => {
                self.levels.suspend();
                self.levels = super::Levels::default();
            }
            _ => {}
        }
        match command {
            Control::Pause => self.paused = true,
            Control::Resume => self.paused = false,
            Control::Volume(value) => self.volume = volume(value),
            Control::Speed(speed) => self.speed = speed,
            Control::Equalizer(curve) => self.equalizer = curve,
            Control::Stop => {
                self.revision = self.revision.wrapping_add(1);
                self.source = None;
                self.http = Session::default();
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
    sample_rate: Arc<AtomicU32>,
    thread: Option<thread::JoinHandle<()>>,
    remote: Remote,
    segments: segments::Bank,
}

impl NativePlaybackEngine {
    pub fn new(
        media: impl LocalMedia,
        client: reqwest::Client,
        filters: Filters,
    ) -> Result<(Self, impl Stream<Item = PlaybackEvent> + Send + 'static), String> {
        let (engine, events) = Self::new_tagged(media, client, filters)?;
        Ok((engine, events.map(|(_, event)| event)))
    }

    pub fn new_tagged(
        media: impl LocalMedia,
        client: reqwest::Client,
        filters: Filters,
    ) -> Result<
        (
            Self,
            impl Stream<Item = (u64, PlaybackEvent)> + Send + 'static,
        ),
        String,
    > {
        let runtime = Handle::try_current().map_err(|error| error.to_string())?;
        let (commands, requests) = watch::channel(Request::default());
        let latest = requests.clone();
        let (events, receiver) = mpsc::channel(8);
        let sample_rate = Arc::new(AtomicU32::new(0));
        let remote = Remote::new(client, filters);
        let mut worker = Worker {
            runtime,
            media: Box::new(media),
            remote: remote.clone(),
            requests,
            events,
            sample_rate: sample_rate.clone(),
        };
        let thread = thread::Builder::new()
            .name("nightingale-player".into())
            .spawn(move || worker.run())
            .map_err(|error| error.to_string())?;
        let engine = Self {
            commands,
            sample_rate,
            thread: Some(thread),
            segments: segments::Bank::new(remote.clone()),
            remote,
        };
        let filtered = receiver.filter_map(move |(revision, event)| {
            ready((latest.borrow().revision == revision).then_some((revision, event)))
        });
        Ok((engine, filtered))
    }

    pub fn revision(&self) -> u64 {
        self.commands.borrow().revision
    }

    pub fn sample_rate(&self) -> Option<u32> {
        let rate = self.sample_rate.load(Ordering::Relaxed);
        (rate != 0).then_some(rate)
    }

    pub fn signal(&self) -> Arc<Signal> {
        self.commands.borrow().signal.clone()
    }

    #[cfg(feature = "desktop")]
    pub(crate) fn levels(&self) -> super::Levels {
        self.commands.borrow().levels.clone()
    }

    /// Only read ahead through the current recording's shared, bounded buffer.
    pub fn preview(&self) -> Option<Preview> {
        let receiver = self.commands.subscribe();
        let request = receiver.borrow().clone();
        let interrupt = Interrupt::new(Handle::try_current().ok()?, receiver, request.revision);
        Preview::new(
            request.source.as_deref()?,
            &self.remote,
            &request.http,
            interrupt,
        )
    }

    pub fn current_cached(&self) -> bool {
        let request = self.commands.borrow();
        match request.source.as_deref() {
            Some(PlaybackSource::Local(_)) => true,
            Some(PlaybackSource::Segments(stream)) => segments::complete(stream),
            Some(_) => request.http.complete(),
            None => false,
        }
    }

    #[cfg(feature = "desktop")]
    pub(crate) fn cached(&self, source: &PlaybackSource) -> bool {
        match source {
            PlaybackSource::Local(_) => true,
            PlaybackSource::Fragments(_) | PlaybackSource::Pcm(_) => false,
            PlaybackSource::Segments(stream) => self.segments.cached(stream),
            PlaybackSource::Preview(..) => false,
            PlaybackSource::Direct(provider, url) => self.remote.cached(provider, url),
        }
    }

    /// Dropping the future cancels a transfer unless playback has claimed it.
    pub fn prefetch(
        &self,
        source: PlaybackSource,
    ) -> impl Future<Output = Result<(), String>> + Send + 'static {
        self.preload(source, false)
    }

    pub(crate) fn preload(
        &self,
        source: PlaybackSource,
        full_only: bool,
    ) -> impl Future<Output = Result<(), String>> + Send + 'static {
        let remote = self.remote.clone();
        let segments = self.segments.clone();
        let current = self.commands.borrow();
        let repeat = (current.source.as_deref() == Some(&source) && current.http.attached())
            .then(|| current.http.clone());
        async move {
            match source {
                PlaybackSource::Local(_) | PlaybackSource::Pcm(_) => Ok(()),
                PlaybackSource::Fragments(source) => {
                    super::fragments::prefetch(&remote, &source).await
                }
                PlaybackSource::Preview(..) => Err(crate::core::FULL_TRACK_REQUIRED.into()),
                PlaybackSource::Direct(provider, url) => {
                    if let Some(session) = repeat {
                        remote.validate(provider, &url)?;
                        return session.finished().await;
                    }
                    remote.prefetch(provider, &url, full_only).await
                }
                PlaybackSource::Segments(source) => {
                    if full_only && !segments::buffer::eligible(&source) {
                        return Ok(());
                    }
                    segments::preload(&remote, &segments.prepare(source)).await
                }
            }
        }
    }

    pub fn clear_cache(&self) {
        self.remote.clear();
        self.segments.clear();
    }

    pub fn cancel_staged(&self) {
        self.remote.cancel_staged();
    }

    fn dispatch(&self, update: impl FnOnce(&mut Request)) -> Result<(), String> {
        if self.thread.as_ref().is_none_or(|t| t.is_finished()) {
            return Err("Аудиопоток недоступен".into());
        }
        self.commands.send_modify(update);
        Ok(())
    }

    pub(crate) fn play_track(
        &self,
        source: PlaybackSource,
        position_ms: u64,
        gain: f32,
        duration_hint: u64,
    ) -> Result<(), String> {
        let source = match source {
            PlaybackSource::Preview(..) => return Err(crate::core::FULL_TRACK_REQUIRED.into()),
            PlaybackSource::Segments(stream) => {
                PlaybackSource::Segments(self.segments.activate(stream))
            }
            other => other,
        };
        let http = self.remote.session(&source);
        self.dispatch(move |current| {
            #[cfg(feature = "desktop")]
            current.levels.suspend();
            *current = Request {
                revision: current.revision.wrapping_add(1),
                source: Some(Arc::new(source)),
                http,
                duration_hint,
                position: position_ms,
                volume: volume(gain),
                speed: current.speed,
                equalizer: current.equalizer,
                ..Request::default()
            };
        })
    }
}

impl PlaybackEngine for NativePlaybackEngine {
    fn play(&self, source: PlaybackSource, position_ms: u64, gain: f32) -> Result<(), String> {
        self.play_track(source, position_ms, gain, 0)
    }

    fn control(&self, command: Control) -> Result<(), String> {
        if let Control::Speed(speed) = command
            && !(50..=200).contains(&speed)
        {
            return Err("Скорость воспроизведения должна быть от 0,5× до 2×".into());
        }
        if let Control::Equalizer(curve) = command
            && !curve.valid()
        {
            return Err("Недопустимое усиление эквалайзера".into());
        }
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
