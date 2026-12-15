use super::{Queue, Repeat, Track, entries::Request};

#[derive(Debug)]
pub struct Context {
    pub list: Queue,
    pub provider: Option<String>,
    // The latest automatic row. Earlier played rows belong to the visible queue.
    pub slot: Option<usize>,
    // At this rank, Previous crosses back into the visible queue.
    pub boundary: Option<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Destination {
    Visible(usize),
    Catalog(usize),
}

impl Queue {
    pub fn mark_played(&mut self) {
        if self.context.as_ref().and_then(|c| c.slot) == Some(self.index) {
            self.projected_played = true;
        }
    }

    pub(super) fn keep_played_order(&mut self) {
        let Some(context) = &mut self.context else {
            return;
        };
        if self
            .order
            .iter()
            .take(self.cursor + 1)
            .enumerate()
            .all(|(rank, &slot)| rank == slot)
        {
            return;
        }
        // Restore only the pending requests to insertion order. Apply the permutation
        // in place, keeping the rows before the cursor in their playback order.
        self.order[self.cursor + 1..].sort_unstable();
        context.slot = context
            .slot
            .and_then(|slot| self.order.iter().position(|&i| i == slot));
        self.index = self.cursor;
        for start in 0..self.order.len() {
            let mut slot = start;
            while self.order[slot] != start {
                let next = std::mem::replace(&mut self.order[slot], slot);
                self.tracks.swap(slot, next);
                slot = next;
            }
            self.order[slot] = slot;
        }
    }

    pub fn play_from(&mut self, mut list: Queue, provider: Option<String>, before_first: bool) {
        let Some(track) = list.current() else {
            return;
        };
        // A past occurrence must never turn the rest of the history into requests.
        let existing = self.tracks.iter().position(|t| t.id == track.id);
        let replay = existing.and_then(|slot| self.take_past(slot)).is_some();
        let existing = existing.filter(|_| !replay);
        let auto = self.context.as_ref().and_then(|c| c.slot);
        if let Some(slot) = existing {
            self.tracks[slot].clone_from(track);
            self.select(slot);
        } else if auto == Some(self.index) && !self.projected_played {
            self.tracks[self.index].clone_from(track);
        } else if before_first && !self.tracks.is_empty() {
            if self.shuffle {
                self.order.insert(0, self.tracks.len());
                self.tracks.push(track.clone());
            } else {
                self.tracks.insert(0, track.clone());
            }
            self.move_to_rank(0);
        } else {
            self.insert_current(track.clone());
        }
        if self.shuffle {
            list.toggle_shuffle();
        }
        self.projected_played =
            replay || self.projected_played && existing.is_some() && existing == auto;
        self.context = Some(Box::new(Context {
            boundary: (self.rank() > 0).then(|| list.rank()),
            list,
            provider,
            slot: (existing.is_none() || existing == auto).then_some(self.index),
        }));
    }

    #[cfg(feature = "desktop")]
    pub(crate) fn play_queued(&mut self, slot: usize) -> bool {
        let Some(track) = self.take_past(slot) else {
            return self.select(slot);
        };
        self.insert_current(track);
        true
    }

    fn insert_current(&mut self, track: Track) {
        let rank = if self.tracks.is_empty() {
            0
        } else {
            self.rank() + 1
        };
        self.insert_after_current(track);
        self.move_to_rank(rank);
    }

    #[cfg(feature = "desktop")]
    pub(crate) fn neighbor(
        &self,
        forward: bool,
        available: impl Fn(&Track) -> bool,
    ) -> Option<Destination> {
        self.destination(forward, false, available)
            .filter(|&next| match next {
                Destination::Visible(rank) => rank != self.rank(),
                Destination::Catalog(rank) => self
                    .context
                    .as_ref()
                    .is_some_and(|c| c.slot != Some(self.index) || c.list.rank() != rank),
            })
    }

    pub(super) fn destination(
        &self,
        forward: bool,
        ended: bool,
        available: impl Fn(&Track) -> bool,
    ) -> Option<Destination> {
        let current = self.current()?;
        if ended && self.repeat == Repeat::One {
            return available(current).then_some(Destination::Visible(self.rank()));
        }
        let wrap = self.repeat == Repeat::All;
        let Some(context) = self.context.as_deref() else {
            return self
                .destination_rank(forward, wrap, available)
                .map(Destination::Visible);
        };
        let projected = context.slot == Some(self.index);
        let list = &context.list;
        let manual_first =
            forward || self.projected_played || context.boundary.is_none_or(|r| r == list.rank());
        if !forward && !projected {
            return self
                .destination_rank(false, wrap, available)
                .map(Destination::Visible);
        }
        if manual_first && let Some(rank) = self.destination_rank(forward, false, &available) {
            return Some(Destination::Visible(rank));
        }
        let eligible = |track: &Track| (projected || track.id != current.id) && available(track);
        if let Some(rank) = list.destination_rank(forward, wrap, eligible) {
            return Some(Destination::Catalog(rank));
        }
        self.destination_rank(forward, wrap, available)
            .map(Destination::Visible)
    }

    // Reuse an entire played cycle on repeat. A matching first ID alone is
    // ambiguous when the same recording occurs more than once.
    fn completed_cycle(
        &self,
        list: &Queue,
        first: usize,
        eligible: impl Fn(&Track) -> bool,
    ) -> Option<usize> {
        let mut start = self.rank() + 1;
        for rank in (first..=list.rank()).rev() {
            let track = &list.tracks[list.slot(rank)?];
            if !eligible(track) {
                continue;
            }
            start = start.checked_sub(1)?;
            if self.tracks[self.slot(start)?].id != track.id {
                return None;
            }
        }
        Some(start)
    }

    pub(super) fn preview(&self, destination: Destination) -> Option<&Track> {
        let (list, rank) = match destination {
            Destination::Visible(rank) => (self, rank),
            Destination::Catalog(rank) => (&self.context.as_ref()?.list, rank),
        };
        list.tracks.get(list.slot(rank)?)
    }

    pub(crate) fn move_to(
        &mut self,
        destination: Destination,
        forward: bool,
        available: impl Fn(&Track) -> bool,
    ) -> bool {
        let rank = match destination {
            Destination::Visible(rank) => return self.move_to_rank(rank),
            Destination::Catalog(rank) => rank,
        };
        let Some(mut context) = self.context.take() else {
            return false;
        };
        if forward
            && rank <= context.list.rank()
            && context.slot == Some(self.index)
            && let Some(start) = self.completed_cycle(&context.list, rank, available)
        {
            self.context = Some(context);
            return self.move_to_rank(start);
        }
        let moved = context.list.move_to_rank(rank);
        if moved && let Some(track) = context.list.current() {
            let replace = context.slot == Some(self.index) && !(forward && self.projected_played);
            let request = self.prepare_request(&track.id);
            if request == Request::Current || replace {
                self.tracks[self.index].clone_from(track);
            } else {
                self.insert_current(track.clone());
            }
            context.slot = Some(self.index);
            if !replace {
                context.boundary = Some(rank);
            }
            self.projected_played =
                request == Request::Moved || request == Request::Current && self.projected_played;
        }
        self.context = Some(context);
        moved
    }
}
