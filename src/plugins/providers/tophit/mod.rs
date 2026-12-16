use super::{Site, Url, links};

pub(super) const SITE: Site = Site {
    aliases: &["www.tophit.com"],
    icon: '\u{f201}',
    ..Site::new("tophit", "TopHit", "tophit.com", parse, [227, 41, 101])
};

fn parse(url: &Url) -> Option<String> {
    let (locale, id) = links::path(url).split_once("/tracks/")?;
    (matches!(locale, "ru" | "en") && links::number(id)).then(|| format!("ru/tracks/{id}"))
}
