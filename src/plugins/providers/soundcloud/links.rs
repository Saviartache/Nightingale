use crate::core::Track;
use reqwest::Url;

fn https(url: &Url) -> bool {
    url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
}

pub(super) fn path(url: &Url) -> Option<&str> {
    if !https(url)
        || !matches!(
            url.domain()?,
            "soundcloud.com" | "www.soundcloud.com" | "m.soundcloud.com"
        )
    {
        return None;
    }
    let path = url.path().strip_prefix('/')?;
    Some(path.strip_suffix('/').unwrap_or(path))
}

fn slug(raw: &str) -> bool {
    (1..=256).contains(&raw.len())
        && raw
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

pub(super) fn profile(raw: &str) -> bool {
    slug(raw)
        && !matches!(
            raw,
            "search"
                | "discover"
                | "pages"
                | "tags"
                | "you"
                | "tracks"
                | "charts"
                | "settings"
                | "upload"
                | "stream"
                | "terms-of-use"
                | "privacy"
                | "signin"
                | "messages"
        )
}

pub(super) fn track(id: &str) -> bool {
    let Some((user, title)) = id.split_once('/') else {
        return false;
    };
    profile(user)
        && slug(title)
        && !matches!(
            title,
            "sets"
                | "albums"
                | "likes"
                | "reposts"
                | "followers"
                | "following"
                | "tracks"
                | "popular-tracks"
                | "comments"
        )
}

pub(super) fn playlist(id: &str) -> bool {
    id.split_once("/sets/")
        .is_some_and(|(user, set)| profile(user) && slug(set))
}

pub(super) fn bookmark(id: &str, title: String) -> Track {
    Track {
        provider: "soundcloud".into(),
        id: format!("soundcloud:{id}"),
        source_id: id.into(),
        title,
        ..Track::default()
    }
}

pub(super) fn artwork(url: &Url) -> bool {
    https(url)
        && matches!(
            url.domain(),
            Some("i1.sndcdn.com" | "i2.sndcdn.com" | "i3.sndcdn.com" | "i4.sndcdn.com")
        )
        && url.query().is_none()
        && url.fragment().is_none()
        && url
            .path()
            .strip_prefix("/artworks-")
            .and_then(|file| file.rsplit_once('.'))
            .is_some_and(|(name, ext)| matches!(ext, "jpg" | "png") && slug(name))
}
