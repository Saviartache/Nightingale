use super::{Site, Url, links};

pub(super) const SITE: Site = Site {
    aliases: &["pandora.com"],
    icon: '\u{f04fe}',
    artwork: &["content-images.p-cdn.com"],
    ..Site::new(
        "pandora",
        "Pandora",
        "www.pandora.com",
        parse,
        [39, 101, 249],
    )
};

fn parse(url: &Url) -> Option<String> {
    let path = links::path(url);
    let mut parts = path.strip_prefix("artist/")?.split('/');
    let fields = [parts.next()?, parts.next()?, parts.next()?];
    let track = parts.next()?.strip_prefix("TR")?;
    (parts.next().is_none()
        && fields.into_iter().all(links::slug)
        && (6..=32).contains(&track.len())
        && track.bytes().all(|b| b.is_ascii_alphanumeric()))
    .then(|| path.into())
}
