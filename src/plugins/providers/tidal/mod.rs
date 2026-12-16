use super::{Site, Url, links};

pub(super) const SITE: Site = Site {
    playback: super::Playback::Subscription,
    aliases: &["www.tidal.com", "listen.tidal.com"],
    artwork: &["resources.tidal.com"],
    icon: '\u{f219}',
    ..Site::new("tidal", "TIDAL", "tidal.com", parse, [15, 177, 191])
};

fn parse(url: &Url) -> Option<String> {
    let path = links::path(url);
    let path = path.strip_prefix("browse/").unwrap_or(path);
    let track = path.strip_prefix("track/")?;
    let id = track.rsplit_once('/').map_or(track, |(_, id)| id);
    (links::number(id) && track.split('/').all(links::slug)).then(|| format!("track/{id}"))
}
