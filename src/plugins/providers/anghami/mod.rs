use super::{Site, links};

pub(super) const SITE: Site = Site {
    aliases: &["www.anghami.com", "anghami.com"],
    icon: '\u{f025}',
    artwork: &["artwork.anghami.com"],
    ..Site::new(
        "anghami",
        "Anghami",
        "play.anghami.com",
        |url| links::numeric(url, "song/"),
        [150, 68, 238],
    )
};
