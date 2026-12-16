pub(crate) mod autostart;
pub(crate) mod desktop;
#[cfg(target_os = "macos")]
pub(crate) mod macos;
#[cfg(windows)]
pub(crate) mod taskbar;
pub(crate) mod work_area;

use crate::core::Track;
use souvlaki::{
    MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig,
    SeekDirection,
};
use std::{sync::Mutex, time::Duration};
use uikit::{Task, futures::channel::mpsc, window};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MediaKey {
    Play,
    Pause,
    Toggle,
    Stop,
    Next,
    Previous,
    Seek(u64),
    Skip(i64),
    Volume(f32),
    Shuffle(bool),
}

impl MediaKey {
    fn from_os(event: MediaControlEvent) -> Option<Self> {
        use MediaControlEvent as Os;
        Some(match event {
            Os::Play => Self::Play,
            Os::Pause => Self::Pause,
            Os::Toggle => Self::Toggle,
            Os::Stop => Self::Stop,
            Os::Next => Self::Next,
            Os::Previous => Self::Previous,
            Os::SetPosition(pos) => Self::Seek(pos.0.as_millis().try_into().ok()?),
            Os::SetVolume(v) if v.is_finite() => Self::Volume(v.clamp(0.0, 1.0) as f32),
            Os::SetShuffle(value) => Self::Shuffle(value),
            Os::Seek(direction) => Self::skip(direction, 10_000),
            Os::SeekBy(direction, duration) => {
                Self::skip(direction, duration.as_millis().try_into().ok()?)
            }
            _ => return None,
        })
    }

    fn skip(direction: SeekDirection, amount: i64) -> Self {
        Self::Skip(match direction {
            SeekDirection::Forward => amount,
            SeekDirection::Backward => -amount,
        })
    }
}

pub fn window_handle(id: window::Id) -> Task<isize> {
    use window::raw_window_handle::RawWindowHandle;
    window::run(id, |window| {
        match window.window_handle().map(|h| h.as_raw()) {
            Ok(RawWindowHandle::Win32(handle)) => handle.hwnd.get(),
            _ => 0,
        }
    })
}

#[derive(Debug)]
pub struct MediaSession {
    controls: MediaControls,
}

impl MediaSession {
    pub fn attach(handle: isize) -> Result<(Self, mpsc::Receiver<MediaKey>), String> {
        if cfg!(windows) && handle == 0 {
            return Err("Не удалось получить окно для медиаклавиш".into());
        }
        let mut controls = MediaControls::new(PlatformConfig {
            dbus_name: "nightingale",
            display_name: "Nightingale",
            hwnd: (handle != 0).then_some(handle as *mut _),
        })
        .map_err(media_error)?;
        let (tx, rx) = mpsc::channel(32);
        let tx = Mutex::new(tx);
        controls
            .attach(move |event| {
                if let Some(key) = MediaKey::from_os(event)
                    && let Ok(mut tx) = tx.lock()
                {
                    // A saturated UI must never block the OS media callback.
                    let _ = tx.try_send(key);
                }
            })
            .map_err(media_error)?;
        Ok((Self { controls }, rx))
    }

    pub fn publish(
        &mut self,
        track: Option<&Track>,
        playing: bool,
        position_ms: u64,
        _volume: f32,
        _shuffle: bool,
    ) -> Result<(), String> {
        #[cfg(target_os = "linux")]
        self.controls
            .set_volume(f64::from(_volume))
            .map_err(media_error)?;
        #[cfg(target_os = "macos")]
        self.controls
            .set_shuffle(Some(_shuffle))
            .map_err(media_error)?;
        let Some(track) = track else {
            return self
                .controls
                .set_playback(MediaPlayback::Stopped)
                .map_err(media_error);
        };
        self.controls
            .set_metadata(MediaMetadata {
                title: label(&track.title),
                artist: label(&track.artist),
                album: label(&track.album),
                duration: (track.duration_ms != 0).then(|| media_time(track.duration_ms)),
                cover_url: None,
            })
            .map_err(media_error)?;
        let progress = Some(MediaPosition(media_time(position_ms)));
        let status = if playing {
            MediaPlayback::Playing { progress }
        } else {
            MediaPlayback::Paused { progress }
        };
        self.controls.set_playback(status).map_err(media_error)
    }
}

fn media_time(ms: u64) -> Duration {
    Duration::from_millis(ms.min(i64::MAX as u64 / 10_000))
}

fn label(text: &str) -> Option<&str> {
    (!text.contains('\0')).then_some(text)
}

fn media_error(error: souvlaki::Error) -> String {
    format!("Системные медиаклавиши недоступны ({error})")
}
