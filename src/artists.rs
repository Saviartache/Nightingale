#[cfg(test)]
#[path = "../tests/artists/mod.rs"]
mod tests;
mod title;

use crate::config::{DIRECT_LINK, LOCAL_LIBRARY};
#[cfg(feature = "desktop")]
use crate::core::Track;

#[cfg(feature = "desktop")]
pub(super) fn clean_title(title: &str) -> &str {
    title::without_feature(title::trim_metadata(title))
}

pub(super) fn safe_query(raw: &str) -> bool {
    raw.len() <= 160
        && raw
            .chars()
            .all(|c| c.is_alphanumeric() || " '-_&.,;’()".contains(c))
}

pub(super) fn known(key: &str) -> bool {
    !matches!(
        key,
        "unknown" | "unknown artist" | "various artists" | "неизвестный исполнитель"
    ) && !key.chars().any(char::is_control)
        && key.chars().any(char::is_alphanumeric)
}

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
fn title_credit<'a>(provider: &str, title: &'a str) -> Option<(&'a str, &'a str)> {
    if matches!(provider, LOCAL_LIBRARY | DIRECT_LINK) {
        return None;
    }
    credited(title)
}

pub(super) fn recording<'a>(provider: &str, artist: &'a str, title: &'a str) -> (&'a str, &'a str) {
    let title = title::trim_metadata(title);
    // Structured catalogs also use " - " to separate a song title from its version.
    if (artist.is_empty() || !matches!(provider, "spotify" | "yandex" | "hitmo" | "zaycev"))
        && let Some((credit, song)) = title_credit(provider, title)
    {
        return (credit, title::without_feature(song.trim()));
    }
    (artist, title::without_feature(title))
}

#[cfg(feature = "desktop")]
pub(super) fn credits<'a>(provider: &str, title: &'a str) -> Option<&'a str> {
    title_credit(provider, title).map(|(artist, _)| artist)
}

#[cfg(feature = "desktop")]
pub(super) fn primary(track: &Track) -> &str {
    credits(&track.provider, &track.title).unwrap_or(&track.artist)
}

#[cfg(feature = "desktop")]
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
