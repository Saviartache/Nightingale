use super::{BAD_ID, Site, Track, Url};
use crate::network::public_url;

pub(super) fn number(value: &str) -> Option<u64> {
    if value.starts_with(['0', '+']) {
        return None;
    }
    value.parse().ok()
}

pub(super) fn track_id(track: &Track) -> Result<u64, String> {
    if track.provider != "zaycev" || track.id.strip_prefix("zaycev:") != Some(&track.source_id) {
        return Err(BAD_ID.into());
    }
    number(&track.source_id).ok_or_else(|| BAD_ID.into())
}

pub(super) fn track(id: u64, title: String) -> Track {
    Track {
        id: format!("zaycev:{id}"),
        provider: "zaycev".into(),
        source_id: id.to_string(),
        title,
        format: "mp3".into(),
        ..Track::default()
    }
}

pub(super) fn musicset(value: &str) -> Option<&str> {
    let (category, slug) = value.split_once('/')?;
    for part in [category, slug] {
        if !(1..=128).contains(&part.len())
            || !part
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
        {
            return None;
        }
    }
    Some(slug)
}

impl Site {
    pub(super) fn artwork(&self, raw: &str) -> bool {
        raw.len() <= 2048
            && public_url(raw).is_ok_and(|url| {
                self.owns(&url, "cdnimg.") && url.path().starts_with("/commonImage/")
            })
    }

    pub(super) fn owns(&self, url: &Url, prefix: &str) -> bool {
        url.domain()
            .and_then(|host| host.strip_prefix(prefix))
            .is_some_and(|domain| domain == "zaycev.net" || Some(domain) == self.base.domain())
    }

    pub(super) fn original(&self, id: u64) -> Url {
        self.url(&format!("/pages/{}/{id}.shtml", id / 100))
    }

    pub(super) fn link<'a>(&self, url: &'a Url, prefix: &str) -> Option<&'a str> {
        if url.scheme() != "https"
            || url.port().is_some()
            || !url.username().is_empty()
            || url.password().is_some()
            || !(self.owns(url, "") || self.owns(url, "www."))
        {
            return None;
        }
        let path = url.path().strip_suffix('/').unwrap_or(url.path());
        path.strip_prefix(prefix)?.strip_suffix(".shtml")
    }

    pub(super) fn track_link(&self, url: &Url) -> Option<Track> {
        let (folder, id) = self.link(url, "/pages/")?.split_once('/')?;
        let id = number(id)?;
        (folder == (id / 100).to_string()).then(|| track(id, format!("Zaycev.net · {id}")))
    }
}
