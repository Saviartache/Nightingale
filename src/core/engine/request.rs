use super::{Control, PlaybackSource, Signal, http::Session};
use crate::core::equalizer::Curve;
use std::sync::Arc;
use std::time::{Duration, Instant};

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
    pub fn update(&mut self, command: Control) {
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

pub(super) fn volume(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}
