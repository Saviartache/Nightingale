use super::{Site, links};

pub(super) const SITE: Site = Site {
    icon: '\u{f04b}',
    ..Site::new(
        "wink_music",
        "Wink Музыка",
        "music.wink.ru",
        |url| links::numeric(url, "track/"),
        [254, 94, 31],
    )
};
