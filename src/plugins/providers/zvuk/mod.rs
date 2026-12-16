use super::{Site, links};

pub(super) const SITE: Site = Site {
    playback: super::Playback::Subscription,
    aliases: &["www.zvuk.com"],
    icon: '\u{f012}',
    artwork: &["cdn-zvuk.com", "cdn-zvooq.com"],
    ..Site::new(
        "zvuk",
        "Звук",
        "zvuk.com",
        |url| links::numeric(url, "track/"),
        [50, 165, 99],
    )
};
