use crate::core::Track;
use std::hash::{BuildHasher, RandomState};

mod context;
mod entries;
pub use context::Context;
#[cfg(feature = "desktop")]
pub(crate) use context::Destination;

#[cfg(test)]
#[path = "../../tests/core/queue.rs"]
mod tests;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

#[derive(Debug, Default)]
pub struct Queue {
    pub tracks: Vec<Track>,
    pub index: usize,
    pub repeat: Repeat,
    pub shuffle: bool,
    pub context: Option<Box<Context>>,
    // A manual queue selection can loop without changing the saved repeat preference.
    queued_repeat: Option<Repeat>,
    // An automatic selection is replaceable until audio actually starts.
    projected_played: bool,
    order: Vec<usize>,
    cursor: usize,
    // Replays can invalidate saved slots and search results without changing the length.
    pub(crate) slot_revision: u64,
}

impl Queue {
    pub fn restore(tracks: Vec<Track>, index: usize) -> Self {
        Self {
            index: index.min(tracks.len().saturating_sub(1)),
            tracks,
            ..Self::default()
        }
    }

    pub fn current(&self) -> Option<&Track> {
        self.tracks.get(self.index)
    }

    pub fn rank(&self) -> usize {
        if self.shuffle {
            self.cursor
        } else {
            self.index
        }
    }

    pub fn slot(&self, rank: usize) -> Option<usize> {
        if self.shuffle {
            self.order.get(rank).copied()
        } else {
            (rank < self.tracks.len()).then_some(rank)
        }
    }

    pub fn clear(&mut self) {
        self.context = None;
        self.queued_repeat = None;
        self.projected_played = false;
        self.tracks.clear();
        self.order.clear();
        self.cursor = 0;
        self.index = 0;
    }

    pub fn shuffle_order(&self) -> Option<&[usize]> {
        self.shuffle.then_some(&self.order)
    }

    pub fn snapshot(&self, mut bookmark: impl FnMut(&Track) -> Track) -> Self {
        self.bookmarked(&mut bookmark)
    }

    fn bookmarked(&self, bookmark: &mut impl FnMut(&Track) -> Track) -> Self {
        Self {
            context: self.context.as_ref().map(|context| {
                Box::new(Context {
                    list: context.list.bookmarked(bookmark),
                    provider: context.provider.clone(),
                    ..**context
                })
            }),
            tracks: self.tracks.iter().map(bookmark).collect(),
            order: self.order.clone(),
            ..*self
        }
    }

    pub fn restore_order(&mut self, order: Vec<usize>) -> bool {
        if order.len() != self.tracks.len() || order.is_empty() {
            return false;
        }
        let mut seen = vec![false; order.len()];
        let mut cursor = 0;
        for (rank, &slot) in order.iter().enumerate() {
            if slot >= seen.len() || std::mem::replace(&mut seen[slot], true) {
                return false;
            }
            if slot == self.index {
                cursor = rank;
            }
        }
        self.shuffle = true;
        self.order = order;
        self.cursor = cursor;
        true
    }

    pub fn select(&mut self, index: usize) -> bool {
        if index >= self.tracks.len() {
            return false;
        }
        if self.search_end().is_some() {
            self.leave_catalog();
        }
        if self.shuffle && self.index != index {
            let Some(rank) = self.order.iter().position(|&slot| slot == index) else {
                return false;
            };
            if rank < self.cursor && self.context.is_some() {
                return self.move_to_rank(rank);
            }
            // Move the selection after the current track, keeping the remaining order.
            if rank < self.cursor {
                self.order[rank..=self.cursor].rotate_left(1);
            } else {
                self.cursor += 1;
                self.order[self.cursor..=rank].rotate_right(1);
            }
        }
        self.index = index;
        true
    }

    pub fn remove(&mut self, index: usize) -> Option<Track> {
        if index >= self.tracks.len() {
            return None;
        }
        let rank = if self.shuffle {
            self.order.iter().position(|&slot| slot == index)?
        } else {
            index
        };
        let track = self.tracks.remove(index);
        self.slot_revision = self.slot_revision.wrapping_add(1);
        if index == self.index && self.search_end() == Some(rank) {
            self.context = None;
        }
        if let Some(context) = &mut self.context {
            context.slot = context
                .slot
                .and_then(|slot| (slot != index).then(|| slot - usize::from(slot > index)));
            if let Some(end) = &mut context.search_end
                && rank <= *end
            {
                *end = end.saturating_sub(1);
            }
        }
        if self.shuffle {
            if rank < self.cursor {
                self.cursor -= 1;
            }
            self.order.retain_mut(|i| {
                if *i == index {
                    return false;
                }
                *i -= usize::from(*i > index);
                true
            });
            self.cursor = self.cursor.min(self.order.len().saturating_sub(1));
            self.index = self.order.get(self.cursor).copied().unwrap_or_default();
        } else if index < self.index || self.index == self.tracks.len() {
            self.index = self.index.saturating_sub(1);
        }
        Some(track)
    }

    pub fn repeat_mode(&self) -> Repeat {
        self.queued_repeat.unwrap_or(self.repeat)
    }

    #[cfg(feature = "desktop")]
    pub(crate) fn set_queue_loop(&mut self, enabled: bool) {
        if let Some(mode) = &mut self.queued_repeat {
            *mode = if enabled { Repeat::All } else { Repeat::Off };
        }
    }

    pub fn cycle_repeat(&mut self) {
        self.repeat = match self.repeat_mode() {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        };
        self.queued_repeat = None;
    }

    pub fn toggle_shuffle(&mut self) {
        let past = self.rank();
        if let Some(context) = &mut self.context {
            if !self.shuffle && past > 0 {
                context.list.reshuffle(context.list.index);
            } else {
                context.list.toggle_shuffle();
            }
            context.boundary = None;
        }
        if self.shuffle {
            self.keep_played_order();
            self.shuffle = false;
            self.order.clear();
        } else {
            self.reshuffle(if self.context.is_some() { past } else { 0 });
        }
    }

    fn reshuffle(&mut self, start: usize) {
        let rng = RandomState::new();
        self.shuffle = true;
        self.order.clear();
        self.cursor = start;
        self.order.extend(0..self.tracks.len());
        if !self.order.is_empty() {
            self.order.swap(start, self.index);
        }
        let fixed = self.search_end().unwrap_or(start);
        for i in (fixed + 2..self.order.len()).rev() {
            let j = fixed + 1 + rng.hash_one(i) as usize % (i - fixed);
            self.order.swap(i, j);
        }
    }

    pub fn advance(&mut self, ended: bool) -> bool {
        self.step_where(true, ended, |_| true)
    }

    pub fn previous(&mut self) -> bool {
        self.step_where(false, false, |_| true)
    }

    pub fn upcoming(&self, ended: bool) -> Option<&Track> {
        self.upcoming_where(ended, |_| true)
    }

    pub fn upcoming_where(
        &self,
        ended: bool,
        available: impl Fn(&Track) -> bool,
    ) -> Option<&Track> {
        let destination = self.destination(true, ended, available)?;
        self.preview(destination)
    }

    fn destination_rank(
        &self,
        forward: bool,
        wrap: bool,
        available: impl Fn(&Track) -> bool,
    ) -> Option<usize> {
        let last = self
            .search_end()
            .unwrap_or(self.tracks.len().checked_sub(1)?);
        let mut rank = self.rank();
        for _ in 0..=last {
            rank = match forward {
                true if rank < last => rank + 1,
                false if rank > 0 => rank - 1,
                _ if !wrap => return None,
                true => 0,
                false => last,
            };
            let slot = self.slot(rank)?;
            if available(self.tracks.get(slot)?) {
                return Some(rank);
            }
        }
        None
    }

    pub fn step_where(
        &mut self,
        forward: bool,
        ended: bool,
        available: impl Fn(&Track) -> bool,
    ) -> bool {
        if ended {
            self.mark_played();
        }
        self.destination(forward, ended, &available)
            .is_some_and(|destination| self.move_to(destination, forward, available))
    }

    fn move_to_rank(&mut self, rank: usize) -> bool {
        let Some(index) = self.slot(rank) else {
            return false;
        };
        self.cursor = rank;
        self.index = index;
        true
    }
}
