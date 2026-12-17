#[cfg(test)]
#[path = "../tests/artists/mod.rs"]
mod tests;

use crate::config::{DIRECT_LINK, LOCAL_LIBRARY};
use crate::core::Track;

pub(super) fn credited(title: &str) -> Option<(&str, &str)> {
    let (artist, song) = [" — ", " – ", " - "]
        .iter()
        .filter_map(|sep| title.split_once(sep))
        .min_by_key(|(name, _)| name.len())?;
    let artist = artist.trim();
    (!artist.is_empty() && artist.len() <= 160 && !song.trim().is_empty()).then_some((artist, song))
}

// Video services often put the channel in the artist field. Local filenames
// and direct links must never be treated as artist queries.
pub(super) fn credits<'a>(provider: &str, title: &'a str) -> Option<&'a str> {
    if matches!(provider, LOCAL_LIBRARY | DIRECT_LINK) {
        return None;
    }
    credited(title).map(|(artist, _)| artist)
}

pub(super) fn primary(track: &Track) -> &str {
    credits(&track.provider, &track.title).unwrap_or(&track.artist)
}

pub(super) fn performers(track: &Track) -> impl Iterator<Item = &str> {
    let extra = credits(&track.provider, &track.title);
    names(&track.artist).chain(extra.into_iter().flat_map(names))
}

pub(super) fn clean(raw: &str) -> &str {
    let name = raw.trim();
    name.strip_suffix(" - Topic").unwrap_or(name).trim_end()
}

pub(super) fn key(raw: &str) -> String {
    clean(raw).to_lowercase()
}

pub(super) fn names(raw: &str) -> impl Iterator<Item = &str> {
    let mut rest = clean(raw);
    std::iter::from_fn(move || {
        while !rest.is_empty() {
            let split = rest.match_indices([' ', ',', ';']).find_map(|(i, _)| {
                [" feat. ", " ft. ", " & ", ", ", " и ", " И ", " x ", "; "]
                    .iter()
                    .find(|sep| {
                        rest[i..]
                            .get(..sep.len())
                            .is_some_and(|s| s.eq_ignore_ascii_case(sep))
                    })
                    .map(|sep| (i, i + sep.len()))
            });
            let (end, next) = split.unwrap_or((rest.len(), rest.len()));
            let name = clean(&rest[..end]);
            rest = &rest[next..];
            if !name.is_empty() {
                return Some(name);
            }
        }
        None
    })
}
