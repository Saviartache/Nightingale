use crate::core::Track;
use reqwest::Url;

fn secure(url: &Url) -> bool {
    url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && url.as_str().len() <= 4096
}

pub(super) fn music_url(url: &Url) -> bool {
    secure(url)
        && matches!(
            url.domain(),
            Some("music.yandex.ru" | "music.yandex.com" | "music.yandex.by" | "music.yandex.kz")
        )
}

pub(super) fn valid_id(id: &str) -> bool {
    !id.starts_with('0')
        && id.len() <= 20
        && id.bytes().all(|b| b.is_ascii_digit())
        && id.parse::<u64>().is_ok()
}

pub(super) fn track_id(track: &Track) -> Result<&str, String> {
    if track.provider != "yandex"
        || !valid_id(&track.source_id)
        || track.id.strip_prefix("yandex:") != Some(&track.source_id)
    {
        return Err("Неверный источник Яндекс Музыки".into());
    }
    Ok(&track.source_id)
}

pub(super) fn track(url: &Url) -> Option<Track> {
    if !music_url(url) {
        return None;
    }
    let path = url.path().strip_prefix('/')?.trim_end_matches('/');
    let path = if let Some(rest) = path.strip_prefix("album/") {
        let (album, path) = rest.split_once('/')?;
        valid_id(album).then_some(path)?
    } else {
        path
    };
    let id = path.strip_prefix("track/")?;
    valid_id(id).then(|| Track {
        provider: "yandex".into(),
        source_id: id.into(),
        id: format!("yandex:{id}"),
        title: format!("Яндекс Музыка · {id}"),
        ..Track::default()
    })
}

pub(super) fn valid_playlist(id: &str) -> bool {
    if let Some((user, kind)) = id.split_once('/') {
        return (1..=128).contains(&user.len())
            && !matches!(user, "." | "..")
            && user
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
            && valid_id(kind);
    }
    let uuid = match id.split_once('.') {
        Some((tag, uuid)) if tag.len() == 2 && tag.bytes().all(|b| b.is_ascii_lowercase()) => uuid,
        Some(_) => return false,
        None => id,
    };
    uuid.len() == 36
        && uuid.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
}

pub(super) fn playlist(url: &Url) -> Option<String> {
    if !music_url(url) {
        return None;
    }
    let path = url.path().trim_end_matches('/');
    let id = if let Some(uuid) = path.strip_prefix("/playlists/") {
        (!uuid.contains('/')).then(|| uuid.to_owned())?
    } else {
        let (owner, kind) = path.strip_prefix("/users/")?.split_once("/playlists/")?;
        format!("{owner}/{kind}")
    };
    valid_playlist(&id).then_some(id)
}

pub(super) fn allows_artwork(url: &Url) -> bool {
    secure(url)
        && url.domain() == Some("avatars.yandex.net")
        && url.path().starts_with("/get-music-content/")
        && url.query().is_none()
        && url.fragment().is_none()
}
