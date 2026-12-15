use crate::app::artists;
use crate::core::Track;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sort {
    #[default]
    Position,
    Title,
    Artist,
    Album,
    Duration,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rule {
    pub query: String,
    pub artist: Option<String>,
    pub sort: Sort,
    pub descending: bool,
    pub favorites: bool,
}

#[derive(Clone, Default)]
pub(super) struct Key {
    title: String,
    credit_len: usize,
    artist: String,
    album: String,
}

impl Key {
    pub(super) fn new(track: &Track) -> Self {
        let title = track.title.trim().to_lowercase();
        Self {
            credit_len: artists::credits(&track.provider, &title).map_or(0, str::len),
            title,
            artist: artists::key(&track.artist),
            album: track.album.trim().to_lowercase(),
        }
    }

    fn contains(&self, term: &str) -> bool {
        self.title.contains(term) || self.artist.contains(term) || self.album.contains(term)
    }

    fn by(&self, artist: &str) -> bool {
        self.artist == artist
            || artists::names(&self.artist).any(|name| name == artist)
            || artists::names(&self.title[..self.credit_len]).any(|name| name == artist)
    }
}

impl Rule {
    pub(super) fn apply(&self, mut tracks: Vec<Track>) -> (Vec<Track>, Vec<Key>) {
        if self.favorites {
            tracks.retain(|t| t.favorite);
        }
        if self.sort == Sort::Position && self.artist.is_none() && self.query.trim().is_empty() {
            if self.descending {
                tracks.reverse();
            }
            let keys = tracks.iter().map(Key::new).collect();
            return (tracks, keys);
        }
        let mut keys: Vec<_> = tracks.iter().map(Key::new).collect();
        let mut order: Vec<_> = (0..tracks.len())
            .filter(self.matches(&keys, &tracks))
            .collect();
        self.sort_slots(&mut order, &keys, &tracks);
        order
            .into_iter()
            .map(|slot| {
                (
                    std::mem::take(&mut tracks[slot]),
                    std::mem::take(&mut keys[slot]),
                )
            })
            .unzip()
    }

    pub(super) fn sort_slots(&self, slots: &mut [usize], keys: &[Key], tracks: &[Track]) {
        if self.sort == Sort::Position {
            if self.descending {
                slots.reverse();
            }
            return;
        }
        slots.sort_unstable_by(|&a, &b| {
            let cmp = match self.sort {
                Sort::Position => unreachable!(),
                Sort::Title => keys[a].title.cmp(&keys[b].title),
                Sort::Artist => keys[a].artist.cmp(&keys[b].artist),
                Sort::Album => keys[a].album.cmp(&keys[b].album),
                Sort::Duration => tracks[a].duration_ms.cmp(&tracks[b].duration_ms),
            };
            let cmp = if self.descending { cmp.reverse() } else { cmp };
            cmp.then_with(|| a.cmp(&b))
        });
    }

    pub(super) fn matches<'a>(
        &self,
        keys: &'a [Key],
        tracks: &'a [Track],
    ) -> impl Fn(&usize) -> bool + use<'a> {
        let terms: Vec<_> = self
            .query
            .split_whitespace()
            .map(str::to_lowercase)
            .collect();
        let artist = self.artist.as_deref().map(artists::key);
        let favorites = self.favorites;
        move |&slot| {
            (!favorites || tracks[slot].favorite)
                && artist.as_deref().is_none_or(|a| keys[slot].by(a))
                && terms.iter().all(|term| keys[slot].contains(term))
        }
    }
}
