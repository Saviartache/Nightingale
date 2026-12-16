use super::{INCOMPLETE, UNAVAILABLE, feed::Media, links, public};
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
    streamable: Option<bool>,
    policy: Option<String>,
    state: Option<String>,
    permalink_url: Option<String>,
    title: Option<String>,
    publisher_metadata: Option<Publisher>,
    duration: Option<u64>,
    full_duration: Option<u64>,
    artwork_url: Option<String>,
    track_authorization: Option<String>,
    media: Option<public::Streams>,
}

#[derive(Deserialize)]
struct Publisher {
    album_title: Option<String>,
}

pub(super) fn label(raw: &str) -> Option<&str> {
    let raw = raw.trim();
    (!raw.is_empty() && raw.len() <= 1024 && !raw.chars().any(char::is_control)).then_some(raw)
}

pub(super) fn artwork(raw: &str) -> Option<String> {
    let url = Url::parse(raw).ok()?;
    if !links::artwork(&url) {
        return None;
    }
    let (name, ext) = url.as_str().rsplit_once('.')?;
    Some(match name.strip_suffix("-large") {
        Some(base) => format!("{base}-t500x500.{ext}"),
        None => url.into(),
    })
}

fn numeric_id(urn: &str, prefix: &str) -> Option<u64> {
    let id = urn.strip_prefix(prefix)?;
    if !matches!(id.as_bytes().first(), Some(b'1'..=b'9')) {
        return None;
    }
    id.parse().ok()
}

impl Sound {
    fn public_url(&self, urn: &str) -> Result<Url, String> {
        if self.kind.as_deref() != Some("track")
            || self.urn.as_deref() != Some(urn)
            || self.public != Some(true)
            || self.sharing.as_deref() != Some("public")
        {
            return Err(UNAVAILABLE.into());
        }
        let raw = self.permalink_url.as_deref().ok_or(INCOMPLETE)?;
        Url::parse(raw).map_err(|_| INCOMPLETE.into())
    }

    fn duration_ms(&self) -> u64 {
        self.full_duration.or(self.duration).unwrap_or_default()
    }

    pub(super) fn media(
        &self,
        urn: &str,
        id: &str,
        client_id: Option<&str>,
    ) -> Result<Media, String> {
        let url = self.public_url(urn)?;
        if !links::track(id)
            || links::path(&url) != Some(id)
            || url.query().is_some()
            || url.fragment().is_some()
            || self.streamable != Some(true)
            || self.state.as_deref() != Some("finished")
            || !matches!(self.policy.as_deref(), Some("ALLOW" | "MONETIZE"))
        {
            return Err(UNAVAILABLE.into());
        }
        let user = self.user.as_deref().ok_or(INCOMPLETE)?;
        let track = numeric_id(urn, "soundcloud:tracks:").ok_or(INCOMPLETE)?;
        let duration_ms = self.duration_ms();
        let variants = self.media.as_ref().map_or_else(Vec::new, |streams| {
            streams.variants(
                track,
                duration_ms,
                client_id,
                self.track_authorization.as_deref(),
            )
        });
        Ok(Media {
            track,
            user: numeric_id(user, "soundcloud:users:").ok_or(INCOMPLETE)?,
            duration_ms,
            variants,
        })
    }

    pub(super) fn discoverable(&self) -> bool {
        // Search cards sometimes omit playback fields. Reject explicit restrictions only.
        self.streamable != Some(false)
            && self.state.as_deref().is_none_or(|s| s == "finished")
            && matches!(self.policy.as_deref(), None | Some("ALLOW" | "MONETIZE"))
    }

    pub(super) fn track(&self, urn: &str, artist: &str) -> Result<Track, String> {
        let url = self.public_url(urn)?;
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
            duration_ms: self.duration_ms(),
            artwork: self.artwork_url.as_deref().and_then(artwork),
            ..links::bookmark(id, title.into())
        })
    }
}
