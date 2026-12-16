use super::{Site, Url, links};

pub(super) const SITE: Site = Site {
    playback: super::Playback::Subscription,
    icon: '\u{f270}',
    artwork: &["m.media-amazon.com", "images-na.ssl-images-amazon.com"],
    ..Site::new(
        "amazon_music",
        "Amazon Music",
        "music.amazon.com",
        parse,
        [16, 185, 218],
    )
};

fn asin(id: &str) -> bool {
    id.len() == 10
        && id
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
}

fn parse(url: &Url) -> Option<String> {
    let path = links::path(url);
    let path = match path.split_once('/') {
        Some((locale, rest)) if locale.len() == 5 && locale.as_bytes()[2] == b'-' => rest,
        _ => path,
    };
    let id = if let Some(album) = path.strip_prefix("albums/") {
        asin(album).then_some(())?;
        links::param(url, "trackAsin")?
    } else {
        path.strip_prefix("tracks/")?.to_owned()
    };
    asin(&id).then(|| format!("tracks/{id}"))
}
