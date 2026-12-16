use super::{Site, links};

pub(super) const SITE: Site = Site {
    aliases: &["boomplay.com"],
    artwork: &["source.boomplaymusic.com"],
    icon: '\u{f144}',
    ..Site::new(
        "boomplay",
        "Boomplay",
        "www.boomplay.com",
        |url| links::numeric(url, "songs/"),
        [0, 163, 219],
    )
};
