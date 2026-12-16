use super::{Site, Url, links};

pub(super) const SITE: Site = Site {
    playback: super::Playback::Subscription,
    aliases: &["m.vk.com", "vk.ru", "music.vk.com"],
    icon: '\u{f189}',
    ..Site::new("vk_music", "VK Музыка", "vk.com", parse, [0, 119, 255])
};

fn parse(url: &Url) -> Option<String> {
    let path = links::path(url);
    let value = path.strip_prefix("audio")?;
    let (owner, song) = value.split_once('_')?;
    (links::number(owner.strip_prefix('-').unwrap_or(owner)) && links::number(song))
        .then(|| path.into())
}
