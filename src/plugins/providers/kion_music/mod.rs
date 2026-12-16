use super::{Site, Url, links};

pub(super) const SITE: Site = Site {
    playback: super::Playback::Subscription,
    icon: '\u{f0510}',
    ..Site::new(
        "kion_music",
        "КИОН Музыка",
        "music.mts.ru",
        parse,
        [239, 42, 63],
    )
};

fn parse(url: &Url) -> Option<String> {
    let path = links::path(url);
    let (artist, tail) = path.strip_prefix("artist/")?.split_once("/albums/")?;
    let (album, track) = tail.split_once('/')?;
    [artist, album, track]
        .into_iter()
        .all(links::number)
        .then(|| path.into())
}
