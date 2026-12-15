use serde::{Deserialize, Serialize};

pub mod engine;
pub mod equalizer;
pub mod queue;
mod segments;

pub use segments::{Chunk, SegmentSource, Segments};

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

#[derive(Clone, PartialEq, Eq)]
pub enum PlaybackSource {
    Local(String),
    Direct(&'static str, String),
    Segments(Segments),
}

impl std::fmt::Debug for PlaybackSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Local(_) => f.write_str("Local"),
            Self::Direct(provider, _) => f.debug_tuple("Direct").field(provider).finish(),
            Self::Segments(source) => source.fmt(f),
        }
    }
}
