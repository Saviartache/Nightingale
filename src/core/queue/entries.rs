use super::{Queue, Track};
use std::hash::{BuildHasher, RandomState};

#[derive(PartialEq, Eq)]
pub(super) enum Request {
    New,
    Current,
    Moved,
}

impl Queue {
    pub fn push(&mut self, track: Track) {
        if self.prepare_request(&track.id) != Request::Current {
            self.push_tail(track);
        }
    }

    pub fn insert_next(&mut self, track: Track) {
        if self.prepare_request(&track.id) != Request::Current {
            self.insert_after_current(track);
            if let Some(end) = self.context.as_mut().and_then(|c| c.search_end.as_mut()) {
                *end += 1;
            }
        }
    }

    // Catalog rows can repeat. Bulk queue requests are deduplicated in one pass.
    // With shuffle on, each row joins the unplayed part of the order at a random rank.
    pub(crate) fn push_row(&mut self, track: Track) {
        if self.shuffle {
            let first = (self.search_end().unwrap_or(self.cursor) + 1).min(self.order.len());
            let span = self.order.len() - first + 1;
            let offset = RandomState::new().hash_one(self.tracks.len()) as usize % span;
            self.order.insert(first + offset, self.tracks.len());
        }
        self.tracks.push(track);
    }

    fn push_tail(&mut self, track: Track) {
        if self.shuffle {
            self.order.push(self.tracks.len());
        }
        self.tracks.push(track);
    }

    pub(super) fn insert_after_current(&mut self, track: Track) {
        if self.tracks.is_empty() {
            self.push_tail(track);
        } else if self.shuffle {
            self.order.insert(self.cursor + 1, self.tracks.len());
            self.tracks.push(track);
        } else {
            if let Some(slot) = self.context.as_mut().and_then(|c| c.slot.as_mut())
                && *slot > self.index
            {
                *slot += 1;
            }
            self.tracks.insert(self.index + 1, track);
        }
    }

    pub(super) fn prepare_request(&mut self, id: &str) -> Request {
        let Some(slot) = self.tracks.iter().position(|track| track.id == id) else {
            return Request::New;
        };
        if slot == self.index {
            return Request::Current;
        }
        self.remove(slot);
        Request::Moved
    }

    pub(super) fn take_past(&mut self, slot: usize) -> Option<Track> {
        let past = if self.shuffle {
            self.order[..self.cursor].contains(&slot)
        } else {
            slot < self.index
        };
        if past { self.remove(slot) } else { None }
    }
}

#[cfg(any(feature = "desktop", all(feature = "catalog", test)))]
impl Queue {
    // Keep the last request per ID in playback order, pinning the active row if needed.
    pub(crate) fn deduplicate(&mut self, keep_current: bool) -> bool {
        use std::collections::HashMap;

        let len = self.tracks.len();
        if len < 2 {
            return false;
        }
        let mut keep = HashMap::with_capacity(len);
        for rank in 0..len {
            let slot = self.slot(rank).unwrap();
            keep.insert(self.tracks[slot].id.as_str(), slot);
        }
        if keep.len() == len {
            return false;
        }
        if keep_current {
            keep.insert(self.tracks[self.index].id.as_str(), self.index);
        }
        if let Some(context) = &mut self.context
            && context.search_end.is_none()
            && let Some(slot) = context.slot.as_mut()
        {
            *slot = keep[self.tracks[*slot].id.as_str()];
        }

        let mut remap = vec![None; len];
        for slot in keep.into_values() {
            remap[slot] = Some(0);
        }
        self.retain_slots(remap, keep_current);
        true
    }

    #[cfg(feature = "desktop")]
    pub(crate) fn retain_upcoming(&mut self, keep: impl Fn(&Track) -> bool) {
        let mut remap = vec![Some(0); self.tracks.len()];
        for rank in self.rank() + 1..self.tracks.len() {
            let slot = self.slot(rank).unwrap();
            if !keep(&self.tracks[slot]) {
                remap[slot] = None;
            }
        }
        if remap.contains(&None) {
            self.retain_slots(remap, true);
        }
    }

    fn retain_slots(&mut self, mut remap: Vec<Option<usize>>, keep_current: bool) {
        for (next, slot) in remap.iter_mut().flatten().enumerate() {
            *slot = next;
        }
        if let Some(end) = self.context.as_mut().and_then(|c| c.search_end.as_mut()) {
            let removed = (0..=*end)
                .filter(|&rank| remap[if self.shuffle { self.order[rank] } else { rank }].is_none())
                .count();
            *end = end.saturating_sub(removed);
        }
        let mut slots = remap.iter();
        self.tracks.retain(|_| slots.next().unwrap().is_some());
        if let Some(context) = &mut self.context {
            context.slot = context.slot.and_then(|slot| remap[slot]);
        }
        if self.shuffle {
            self.order.retain_mut(|slot| {
                let Some(new) = remap[*slot] else {
                    return false;
                };
                *slot = new;
                true
            });
        }
        if keep_current {
            self.index = remap[self.index].unwrap();
            if self.shuffle {
                self.cursor = self.order.iter().position(|&i| i == self.index).unwrap();
            }
        } else {
            self.move_to_rank(0);
        }
        self.slot_revision = self.slot_revision.wrapping_add(1);
    }
}
