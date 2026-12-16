use super::{Site, links};

pub(super) const SITE: Site = Site {
    playback: super::Playback::Subscription,
    aliases: &["play.qobuz.com", "www.qobuz.com"],
    artwork: &["static.qobuz.com"],
    icon: '\u{f05f5}',
    ..Site::new(
        "qobuz",
        "Qobuz",
        "open.qobuz.com",
        |url| links::numeric(url, "track/"),
        [24, 173, 206],
    )
};
