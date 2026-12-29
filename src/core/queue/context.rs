use super::{Queue, Repeat, Track, entries::Request};

#[derive(Debug)]
pub struct Context {
    pub list: Queue,
    pub provider: Option<String>,
    // The latest automatic row. Earlier played rows belong to the visible queue.
    pub slot: Option<usize>,
    // At this rank, Previous crosses back into the visible queue.
    pub boundary: Option<usize>,
    // Search follows visible history and explicit Play Next requests up to this rank.
    // Later rows wait until the results run out.
    pub search_end: Option<usize>,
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
        let keep = context.search_end.unwrap_or(self.cursor) + 1;
        if self
            .order
            .iter()
            .take(keep)
            .enumerate()
            .all(|(rank, &slot)| rank == slot)
        {
            return;
        }
        // Restore only the pending requests to insertion order. Apply the permutation
        // in place, keeping the rows before the cursor in their playback order.
        self.order[keep..].sort_unstable();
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

    pub fn play_from(&mut self, list: Queue, provider: Option<String>, before_first: bool) {
        self.start_list(list, provider, before_first, false);
    }

    pub fn play_search(&mut self, list: Queue, provider: Option<String>, before_first: bool) {
        self.start_list(list, provider, before_first, true);
    }

    pub(crate) fn search_end(&self) -> Option<usize> {
        self.context.as_ref()?.search_end
    }

    pub(super) fn leave_catalog(&mut self) {
        self.context = None;
        self.projected_played = false;
    }

    fn start_list(
        &mut self,
        mut list: Queue,
        provider: Option<String>,
        before_first: bool,
        search: bool,
    ) {
        let Some(track) = list.current() else {
            return;
        };
        self.queued_repeat = None;
        // A past occurrence must never turn the rest of the history into requests.
        let existing = self.tracks.iter().position(|t| t.id == track.id);
        let replay = existing.and_then(|slot| self.take_past(slot)).is_some();
        let mut existing = existing.filter(|_| !replay);
        // Move a matching request to the selection, without skipping requests ahead of it.
        if search
            && let Some(slot) = existing
            && slot != self.index
        {
            self.remove(slot);
            existing = None;
        }
        let auto = self.context.as_ref().and_then(|c| c.slot);
        if let Some(slot) = existing {
            self.tracks[slot].clone_from(track);
            if slot != self.index {
                self.select(slot);
            }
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
            search_end: search.then(|| self.rank()),
            list,
            provider,
            slot: (search || existing.is_none() || existing == auto).then_some(self.index),
        }));
    }

    pub fn play_queued(&mut self, slot: usize) -> bool {
        if let Some(track) = self.take_past(slot) {
            self.insert_current(track);
        } else if !self.select(slot) {
            return false;
        }
        self.leave_catalog();
        self.queued_repeat = (self.repeat == Repeat::Off).then_some(Repeat::All);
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
        let repeat = self.repeat_mode();
        if ended && repeat == Repeat::One {
            return available(current).then_some(Destination::Visible(self.rank()));
        }
        let wrap = repeat == Repeat::All;
        let Some(context) = self.context.as_deref() else {
            return self
                .destination_rank(forward, wrap, available)
                .map(Destination::Visible);
        };
        let projected = context.slot == Some(self.index);
        let list = &context.list;
        let visible_first =
            forward || self.projected_played || context.boundary.is_none_or(|r| r == list.rank());
        if !forward && !projected {
            return self
                .destination_rank(false, wrap, available)
                .map(Destination::Visible);
        }
        if visible_first && let Some(rank) = self.destination_rank(forward, false, &available) {
            return Some(Destination::Visible(rank));
        }
        let eligible = |track: &Track| (projected || track.id != current.id) && available(track);
        if let Some(rank) = list.destination_rank(forward, wrap, eligible) {
            return Some(Destination::Catalog(rank));
        }
        if forward && let Some(end) = context.search_end {
            return self.deferred_rank(end, available).map(Destination::Visible);
        }
        self.destination_rank(forward, wrap, available)
            .map(Destination::Visible)
    }

    // Requests held back by a search start right after its last visible rank.
    fn deferred_rank(&self, end: usize, available: impl Fn(&Track) -> bool) -> Option<usize> {
        (end + 1..self.tracks.len()).find(|&rank| {
            self.slot(rank)
                .is_some_and(|slot| available(&self.tracks[slot]))
        })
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
            Destination::Visible(rank) => {
                if self.search_end().is_some_and(|end| rank > end) {
                    self.leave_catalog();
                    // The saved context may hold no slot to compare, so force a full rewrite.
                    self.slot_revision = self.slot_revision.wrapping_add(1);
                }
                return self.move_to_rank(rank);
            }
            Destination::Catalog(rank) => rank,
        };
        let Some(context) = self.context.as_ref() else {
            return false;
        };
        if forward
            && rank <= context.list.rank()
            && context.slot == Some(self.index)
            && let Some(start) = self.completed_cycle(&context.list, rank, available)
        {
            return self.move_to_rank(start);
        }
        let Some(track) = self.preview(destination).cloned() else {
            return false;
        };
        let replace = context.slot == Some(self.index) && !(forward && self.projected_played);
        // Keep the context attached while removing duplicates so its ranks move too.
        let request = self.prepare_request(&track.id);
        if request == Request::Current || replace {
            self.tracks[self.index] = track;
        } else {
            self.insert_current(track);
        }
        let current = self.rank();
        let context = self.context.as_mut().unwrap();
        context.list.move_to_rank(rank);
        context.slot = Some(self.index);
        if forward && context.search_end.is_some() {
            context.search_end = Some(current);
        }
        if !replace {
            context.boundary = Some(rank);
        }
        self.projected_played =
            request == Request::Moved || request == Request::Current && self.projected_played;
        true
    }
}
