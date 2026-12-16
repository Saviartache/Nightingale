use super::{Playback, Site, Url, links};

pub(super) const SITE: Site = Site {
    aliases: &["deezer.com"],
    artwork: &["cdn-images.dzcdn.net", "e-cdns-images.dzcdn.net"],
    icon: '\u{f00e9}',
    playback: Playback::Subscription,
    ..Site::new("deezer", "Deezer", "www.deezer.com", parse, [154, 64, 255])
};

fn parse(url: &Url) -> Option<String> {
    let path = links::path(url);
    let path = match path.split_once('/') {
        Some((lang, path)) if lang.len() == 2 && lang.bytes().all(|b| b.is_ascii_lowercase()) => {
            path
        }
        _ => path,
    };
    links::number(path.strip_prefix("track/")?).then(|| path.into())
}
