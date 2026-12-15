use super::{INCOMPLETE, UNAVAILABLE, links};
use crate::core::Track;
use reqwest::Url;
use serde::Deserialize;

// Larger collections also contain URN-only placeholders for later pages.
#[derive(Deserialize)]
pub(super) struct Sound {
    pub(super) user: Option<String>,
    kind: Option<String>,
    urn: Option<String>,
    public: Option<bool>,
    sharing: Option<String>,
    permalink_url: Option<String>,
    title: Option<String>,
    publisher_metadata: Option<Publisher>,
    duration: Option<u64>,
    full_duration: Option<u64>,
    artwork_url: Option<String>,
}

#[derive(Deserialize)]
struct Publisher {
    album_title: Option<String>,
}

fn label(raw: &str) -> Option<&str> {
    let raw = raw.trim();
    (!raw.is_empty() && raw.len() <= 1024 && !raw.chars().any(char::is_control)).then_some(raw)
}

fn artwork(raw: &str) -> Option<String> {
    let url = Url::parse(raw).ok()?;
    if !links::artwork(&url) {
        return None;
    }
    Some(match url.as_str().strip_suffix("-large.jpg") {
        Some(base) => format!("{base}-t500x500.jpg"),
        None => url.into(),
    })
}

impl Sound {
    pub(super) fn track(&self, urn: &str, artist: &str) -> Result<Track, String> {
        if self.kind.as_deref() != Some("track")
            || self.urn.as_deref() != Some(urn)
            || self.public != Some(true)
            || self.sharing.as_deref() != Some("public")
        {
            return Err(UNAVAILABLE.into());
        }
        let raw = self.permalink_url.as_deref().ok_or(INCOMPLETE)?;
        let url = Url::parse(raw).map_err(|_| INCOMPLETE)?;
        let id = links::path(&url)
            .filter(|id| links::track(id))
            .ok_or(INCOMPLETE)?;
        let title = self.title.as_deref().and_then(label).ok_or(INCOMPLETE)?;
        let album = self
            .publisher_metadata
            .as_ref()
            .and_then(|p| p.album_title.as_deref())
            .and_then(label)
            .unwrap_or_default();
        Ok(Track {
            artist: label(artist).ok_or(INCOMPLETE)?.into(),
            album: album.into(),
            duration_ms: self.full_duration.or(self.duration).unwrap_or_default(),
            artwork: self.artwork_url.as_deref().and_then(artwork),
            ..links::bookmark(id, title.into())
        })
    }
}
