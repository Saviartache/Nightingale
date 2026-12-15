mod equalizer;
mod http;
mod native;
mod output;
mod segments;
mod worker;

#[cfg(test)]
#[path = "../../../tests/core/engine/mod.rs"]
mod tests;

use crate::core::PlaybackSource;
pub use native::NativePlaybackEngine;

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
    Equalizer(crate::core::equalizer::Curve),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlaybackEvent {
    Started(u64),
    Position(u64),
    Ended,
    Failed(String),
}

pub trait PlaybackEngine {
    fn play(&self, source: PlaybackSource, position_ms: u64, volume: f32) -> Result<(), String>;
    fn control(&self, command: Control) -> Result<(), String>;
}
