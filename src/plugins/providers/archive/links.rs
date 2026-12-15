use crate::core::Track;
use reqwest::Url;

pub(super) fn identifier(id: &str) -> bool {
    id.len() <= 100
        && id.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric)
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

fn filename(name: &str) -> bool {
    name.len() <= 1024
        && name
            .rsplit_once('.')
            .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("mp3"))
        && !name.contains('\\')
        && !name.chars().any(char::is_control)
        && !name.split('/').any(|s| matches!(s, "" | "." | ".."))
}

pub(super) fn split(source: &str) -> Option<(&str, &str)> {
    let (id, name) = source.split_once('/')?;
    (identifier(id) && filename(name)).then_some((id, name))
}

pub(super) fn trusted_origin(url: &Url) -> bool {
    url.scheme() == "https"
        && url.domain() == Some("archive.org")
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
}

pub(super) fn album(url: &Url) -> Option<&str> {
    let path = url.path().strip_prefix("/details/")?;
    let id = path.strip_suffix('/').unwrap_or(path);
    (trusted_origin(url) && identifier(id)).then_some(id)
}

pub(super) fn track(url: &Url) -> Option<Track> {
    if !trusted_origin(url) || url.path().len() > 4096 {
        return None;
    }
    let mut parts = url.path_segments()?;
    let route = parts.next()?;
    if !matches!(route, "details" | "download") {
        return None;
    }
    let id = parts.next()?;
    if !identifier(id) {
        return None;
    }
    let name = decode(parts, route == "details")?;
    entry(id, &name)
}

// Archive's details links use '+' for spaces, file downloads use literal '+'.
fn decode<'a>(parts: impl Iterator<Item = &'a str>, details: bool) -> Option<String> {
    let mut decoded = Vec::new();
    for part in parts {
        if part.is_empty() {
            return None;
        }
        if !decoded.is_empty() {
            decoded.push(b'/');
        }
        let mut bytes = part.bytes();
        while let Some(b) = bytes.next() {
            decoded.push(match b {
                b'+' if details => b' ',
                b'%' => {
                    let hi = (bytes.next()? as char).to_digit(16)?;
                    let lo = (bytes.next()? as char).to_digit(16)?;
                    let byte = (hi * 16 + lo) as u8;
                    if byte == b'/' {
                        return None;
                    }
                    byte
                }
                _ => b,
            });
        }
    }
    String::from_utf8(decoded).ok()
}

pub(super) fn original(source: &str) -> Option<Url> {
    let mut url = Url::parse("https://archive.org/details").ok()?;
    url.path_segments_mut().ok()?.extend(source.split('/'));
    Url::parse(&url.as_str().replace('+', "%2B")).ok()
}

pub(super) fn entry(id: &str, name: &str) -> Option<Track> {
    if !filename(name) {
        return None;
    }
    let source_id = format!("{id}/{name}");
    Some(Track {
        id: format!("archive:{source_id}"),
        provider: "archive".into(),
        source_id,
        title: name.rsplit('/').next()?.into(),
        format: "mp3".into(),
        ..Track::default()
    })
}

pub(super) fn media_base(server: &str, dir: &str, id: &str) -> Option<Url> {
    let host = server.strip_suffix(".us.archive.org")?;
    let node = host
        .strip_prefix("ia")
        .or_else(|| host.strip_prefix("dn"))?;
    let (drive, item) = dir.strip_prefix('/')?.split_once("/items/")?;
    if item != id
        || node.len() != 6
        || !(1..=3).contains(&drive.len())
        || !node
            .bytes()
            .chain(drive.bytes())
            .all(|b| b.is_ascii_digit())
    {
        return None;
    }
    Url::parse(&format!("https://{server}{dir}")).ok()
}
