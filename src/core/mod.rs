use serde::{Deserialize, Serialize};

pub mod engine;
pub mod equalizer;
#[cfg(test)]
#[path = "../../tests/core/fmp4.rs"]
pub(crate) mod fmp4;
mod fragments;
mod pcm;
pub mod queue;
mod segments;

pub use fragments::{FragmentSource, Fragments};
pub use pcm::{Packets, PcmSource, PcmStream};
pub use segments::{Chunk, SegmentError, SegmentSource, Segments};

pub fn supports_format(format: &str) -> bool {
    matches!(format, "mp3" | "flac" | "wav" | "m4a" | "ogg" | "aiff")
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Track {
    pub id: String,
    pub provider: String,
    pub source_id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_ms: u64,
    pub format: String,
    pub quality: String,
    pub artwork: Option<String>,
    pub local_path: Option<String>,
    pub favorite: bool,
}

impl Track {
    pub fn bitrate_kbps(&self) -> Option<u32> {
        self.quality_value(&["кбит/с", "kb/s", "kbps", ""])
            .filter(|&value| (1..=99_999).contains(&value))
    }

    pub fn sample_rate_hz(&self) -> Option<u32> {
        self.quality_value(&["Гц", "Hz"])
            .filter(|&value| (1_000..=999_999).contains(&value))
    }

    fn quality_value(&self, units: &[&str]) -> Option<u32> {
        self.quality.split('·').find_map(|part| {
            let part = part.trim();
            let (value, unit) = part.split_once(char::is_whitespace).unwrap_or((part, ""));
            if units.contains(&unit.trim()) && value.bytes().all(|b| b.is_ascii_digit()) {
                value.parse().ok()
            } else {
                None
            }
        })
    }
}

pub(crate) const FULL_TRACK_REQUIRED: &str = "Полная версия записи недоступна";

#[derive(Clone, PartialEq, Eq)]
pub enum PlaybackSource {
    Local(String),
    Direct(&'static str, String),
    Preview(&'static str, String),
    Segments(Segments),
    Fragments(Fragments),
    Pcm(PcmStream),
}

impl std::fmt::Debug for PlaybackSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Local(_) => f.write_str("Local"),
            Self::Direct(provider, _) => f.debug_tuple("Direct").field(provider).finish(),
            Self::Preview(provider, _) => f.debug_tuple("Preview").field(provider).finish(),
            Self::Segments(source) => source.fmt(f),
            Self::Fragments(source) => source.fmt(f),
            Self::Pcm(source) => source.fmt(f),
        }
    }
}
