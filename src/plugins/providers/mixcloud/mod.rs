use super::{Site, Url, links};

pub(super) const SITE: Site = Site {
    aliases: &["mixcloud.com"],
    artwork: &["thumbnailer.mixcloud.com"],
    icon: '\u{f289}',
    ..Site::new(
        "mixcloud",
        "Mixcloud",
        "www.mixcloud.com",
        parse,
        [88, 98, 244],
    )
};

fn parse(url: &Url) -> Option<String> {
    let (user, show) = links::path(url).split_once('/')?;
    if matches!(
        user,
        "discover" | "categories" | "search" | "live" | "settings" | "upload" | "login"
    ) || matches!(
        show,
        "uploads" | "favorites" | "stream" | "playlists" | "followers" | "following"
    ) {
        return None;
    }
    (links::slug(user) && links::slug(show)).then(|| format!("{user}/{show}/"))
}
