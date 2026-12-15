use crate::core::Track;
use crate::plugins::providers::ProviderRegistry;
use reqwest::Url;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Link<'a> {
    kind: &'a str,
    id: &'a str,
}

impl<'a> Link<'a> {
    fn new(kind: &'a str, id: &'a str) -> Option<Self> {
        (matches!(kind, "track" | "album" | "playlist")
            && id.len() == 22
            && id.bytes().all(|b| b.is_ascii_alphanumeric()))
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

    pub(super) fn track(self, title: Option<String>) -> Track {
        let source_id = format!("{}:{}", self.kind, self.id);
        Track {
            id: format!("spotify:{source_id}"),
            provider: "spotify".into(),
            source_id,
            title: title.unwrap_or_else(|| format!("Spotify · {}", self.id)),
            ..Track::default()
        }
    }

    pub(super) fn original(self) -> Url {
        let mut url = Url::parse("https://open.spotify.com").expect("static URL");
        url.path_segments_mut()
            .expect("HTTPS URL")
            .extend([self.kind, self.id]);
        url
    }

    pub(super) fn oembed(self) -> Url {
        let mut url = Url::parse("https://open.spotify.com/oembed").expect("static URL");
        url.query_pairs_mut()
            .append_pair("url", self.original().as_str());
        url
    }
}

pub(super) fn search_url(query: &str) -> Result<Url, String> {
    let query = ProviderRegistry::external_query(query)?;
    let mut url = Url::parse("https://open.spotify.com/search").expect("static URL");
    if !query.is_empty() {
        url.path_segments_mut().expect("HTTPS URL").push(query);
    }
    Ok(url)
}
