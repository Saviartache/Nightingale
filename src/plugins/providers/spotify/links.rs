use crate::core::Track;
use crate::plugins::providers::{CatalogItem, CatalogKind};
use librespot_core::SpotifyId;
use reqwest::Url;

pub(super) fn valid_id(id: &str) -> bool {
    id.len() == 22 && id.bytes().all(|b| b.is_ascii_alphanumeric())
}

pub(super) fn track_id(uri: &str) -> Option<SpotifyId> {
    SpotifyId::from_base62(uri.strip_prefix("spotify:track:")?).ok()
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Link<'a> {
    pub(super) kind: &'a str,
    pub(super) id: &'a str,
}

impl<'a> Link<'a> {
    fn new(kind: &'a str, id: &'a str) -> Option<Self> {
        (matches!(kind, "track" | "album" | "playlist" | "artist") && valid_id(id))
            .then_some(Self { kind, id })
    }

    pub(super) fn from_url(url: &'a Url) -> Option<Self> {
        if url.scheme() != "https"
            || url.domain() != Some("open.spotify.com")
            || url.port().is_some()
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return None;
        }
        let path = url.path().strip_prefix('/')?;
        let path = path.strip_suffix('/').unwrap_or(path);
        let (prefix, rest) = path.split_once('/')?;
        let locale = prefix
            .strip_prefix("intl-")
            .is_some_and(|s| s.len() == 2 && s.bytes().all(|c| c.is_ascii_lowercase()));
        if prefix == "embed" || locale {
            let (kind, id) = rest.split_once('/')?;
            Self::new(kind, id)
        } else {
            Self::new(prefix, rest)
        }
    }

    pub(super) fn from_id(id: &'a str) -> Option<Self> {
        let (kind, id) = id.strip_prefix("spotify:").unwrap_or(id).split_once(':')?;
        Self::new(kind, id)
    }

    pub(super) fn track(self) -> Option<Track> {
        let source_id = format!("track:{}", self.id);
        (self.kind == "track").then(|| Track {
            id: format!("spotify:{source_id}"),
            provider: "spotify".into(),
            source_id,
            title: format!("Spotify · {}", self.id),
            ..Track::default()
        })
    }

    pub(super) fn catalog(self) -> Option<CatalogItem> {
        let kind = match self.kind {
            "album" => CatalogKind::Album,
            "artist" => CatalogKind::Artist,
            _ => return None,
        };
        Some(CatalogItem {
            kind,
            id: self.id.into(),
            title: String::new(),
            subtitle: String::new(),
            year: None,
        })
    }

    pub(super) fn original(self) -> Url {
        let mut url = Url::parse("https://open.spotify.com").expect("static URL");
        url.path_segments_mut()
            .expect("HTTPS URL")
            .extend([self.kind, self.id]);
        url
    }
}
