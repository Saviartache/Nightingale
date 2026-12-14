use crate::core::Track;
use std::hash::{BuildHasher, RandomState};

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
    order: Vec<usize>,
    cursor: usize,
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

    pub fn shuffle_order(&self) -> Option<&[usize]> {
        self.shuffle.then_some(&self.order)
    }

    pub fn snapshot(&self, bookmark: impl FnMut(&Track) -> Track) -> Self {
        Self {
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

    pub fn push(&mut self, track: Track) {
        if self.shuffle {
            self.order.push(self.tracks.len());
        }
        self.tracks.push(track);
    }

    pub fn select(&mut self, index: usize) -> bool {
        if index >= self.tracks.len() {
            return false;
        }
        if self.shuffle && self.index != index {
            let Some(rank) = self.order.iter().position(|&slot| slot == index) else {
                return false;
            };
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

    pub fn remove(&mut self, index: usize) {
        if index >= self.tracks.len() {
            return;
        }
        self.tracks.remove(index);
        if self.shuffle {
            if self.order[..self.cursor].contains(&index) {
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
    }

    pub fn cycle_repeat(&mut self) {
        self.repeat = match self.repeat {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        };
    }

    pub fn toggle_shuffle(&mut self) {
        self.shuffle = !self.shuffle;
        if self.shuffle {
            self.reshuffle();
        } else {
            self.order.clear();
        }
    }

    fn reshuffle(&mut self) {
        let rng = RandomState::new();
        self.order.clear();
        self.cursor = 0;
        self.order.extend(0..self.tracks.len());
        if !self.order.is_empty() {
            self.order.swap(0, self.index);
        }
        for i in (2..self.order.len()).rev() {
            self.order.swap(i, 1 + rng.hash_one(i) as usize % i);
        }
    }

    pub fn advance(&mut self, ended: bool) -> bool {
        self.step(true, ended)
    }

    pub fn previous(&mut self) -> bool {
        self.step(false, false)
    }

    pub fn upcoming(&self, ended: bool) -> Option<&Track> {
        let (_, slot) = self.destination(true, ended)?;
        self.tracks.get(slot)
    }

    fn destination(&self, forward: bool, ended: bool) -> Option<(usize, usize)> {
        let last = self.tracks.len().checked_sub(1)?;
        let cursor = if self.shuffle {
            self.cursor
        } else {
            self.index
        };
        let next = match forward {
            _ if ended && self.repeat == Repeat::One => cursor,
            true if cursor < last => cursor + 1,
            false if cursor > 0 => cursor - 1,
            _ if self.repeat != Repeat::All => return None,
            true => 0,
            false => last,
        };
        let slot = if self.shuffle {
            *self.order.get(next)?
        } else {
            next
        };
        Some((next, slot))
    }

    fn step(&mut self, forward: bool, ended: bool) -> bool {
        let Some((cursor, index)) = self.destination(forward, ended) else {
            return false;
        };
        self.cursor = cursor;
        self.index = index;
        true
    }
}
