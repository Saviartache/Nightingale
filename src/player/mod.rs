use crate::core::Track;
use std::hash::{BuildHasher, RandomState};

#[cfg(test)]
#[path = "../../tests/player/mod.rs"]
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
        self.index = index;
        if self.shuffle {
            self.reshuffle();
        }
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
        if ended && self.repeat == Repeat::One {
            return self.current().is_some();
        }
        self.step(true)
    }

    pub fn previous(&mut self) -> bool {
        self.step(false)
    }

    fn step(&mut self, forward: bool) -> bool {
        if self.tracks.is_empty() {
            return false;
        }
        let cursor = if self.shuffle {
            self.cursor
        } else {
            self.index
        };
        let last = self.tracks.len() - 1;
        let next = match forward {
            true if cursor < last => cursor + 1,
            false if cursor > 0 => cursor - 1,
            _ if self.repeat != Repeat::All => return false,
            true => 0,
            false => last,
        };
        self.index = if self.shuffle {
            self.cursor = next;
            self.order[next]
        } else {
            next
        };
        true
    }
}
