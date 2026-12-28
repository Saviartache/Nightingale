#[cfg(any(feature = "hitmo", feature = "spotify", feature = "yandex"))]
use crate::core::Track;

#[cfg(any(feature = "hitmo", feature = "spotify", feature = "yandex"))]
pub(super) type DatedTrack = (Option<(u16, u8, u8)>, Track);

// Keep the service's relevance order for ties and undated recordings.
#[cfg(any(feature = "hitmo", feature = "spotify", feature = "yandex"))]
pub(super) fn newest_first(mut rows: Vec<DatedTrack>) -> Vec<Track> {
    rows.sort_by_key(|row| std::cmp::Reverse(row.0));
    rows.into_iter().map(|(_, track)| track).collect()
}

#[cfg(any(feature = "hitmo", feature = "soundcloud", feature = "spotify"))]
pub(super) fn date(raw: &str) -> Option<(u16, u8, u8)> {
    let year = raw.get(..4)?.parse::<u16>().ok().filter(|y| *y >= 1000)?;
    let component = |start: usize, max: u8| {
        raw.get(start..start + 3)?
            .strip_prefix('-')?
            .parse::<u8>()
            .ok()
            .filter(|n| (1..=max).contains(n))
    };
    let month = component(4, 12).unwrap_or_default();
    let day = if month == 0 {
        0
    } else {
        component(7, 31).unwrap_or_default()
    };
    Some((year, month, day))
}
