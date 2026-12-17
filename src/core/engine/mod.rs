mod equalizer;
mod fragments;
mod http;
#[cfg(feature = "desktop")]
mod meter;
mod native;
mod output;
mod preview;
pub(crate) mod retry;
mod segments;
mod stream;
mod waveform;
mod worker;

#[cfg(test)]
#[path = "../../../tests/core/engine/mod.rs"]
mod tests;

use crate::core::PlaybackSource;
#[cfg(feature = "desktop")]
pub(crate) use meter::Levels;
pub use native::NativePlaybackEngine;
pub use preview::Preview;
pub use waveform::Signal;
#[cfg(feature = "desktop")]
pub(crate) use waveform::{BINS, normalize};

pub(crate) const NORMAL_SPEED: u16 = 100;
const BLOCKS_PER_SECOND: u32 = 4;
#[cfg(feature = "desktop")]
pub(crate) const POSITION_INTERVAL_MS: u64 = 1000 / BLOCKS_PER_SECOND as u64;
const MAX_RECORDING: usize = 32 * 1024 * 1024;

pub trait LocalMedia: Send + 'static {
    fn open_audio(&self, path: &str) -> Result<std::fs::File, String>;
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Control {
    Pause,
    Resume,
    Stop,
    Seek(u64),
    Volume(f32),
    /// Playback rate as a percentage (50–200), with proportional pitch.
    Speed(u16),
    Equalizer(crate::core::equalizer::Curve),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlaybackEvent {
    Started(u64),
    Position(u64),
    Buffering(bool),
    OutputUnavailable,
    Interrupted,
    Ended,
    Failed(String),
}

pub trait PlaybackEngine {
    fn play(&self, source: PlaybackSource, position_ms: u64, volume: f32) -> Result<(), String>;
    fn control(&self, command: Control) -> Result<(), String>;
}
