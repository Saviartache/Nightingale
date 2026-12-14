use serde::{Deserialize, Serialize};

mod provider;
pub use provider::*;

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

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlaybackSource {
    Local(String),
    Direct(String),
}
