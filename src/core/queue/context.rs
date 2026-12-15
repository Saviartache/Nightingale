use super::{Queue, Repeat, Track};

#[derive(Debug)]
pub struct Context {
    pub list: Queue,
    pub provider: Option<String>,
    // Only the playing row is projected into the editable queue.
    pub slot: Option<usize>,
    // Going back across a manual interruption must return to the manual track.
    pub boundary: Option<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Destination {
    Visible(usize),
    Catalog(usize),
}

impl Queue {
    pub fn play_from(&mut self, mut list: Queue, provider: Option<String>, before_first: bool) {
        let Some(track) = list.current() else {
            return;
        };
        let auto = self.context.as_ref().and_then(|c| c.slot);
        let existing = self.tracks.iter().position(|t| t.id == track.id);
        if let Some(slot) = existing {
            self.select(slot);
        } else if auto == Some(self.index) {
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
        self.context = Some(Box::new(Context {
            list,
            provider,
            slot: (existing.is_none() || existing == auto).then_some(self.index),
            boundary: None,
        }));
    }

    fn insert_current(&mut self, track: Track) {
        let rank = if self.tracks.is_empty() {
            0
        } else {
            self.rank() + 1
        };
        self.insert_next(track);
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
        let manual_first = forward || !projected || context.boundary == Some(list.rank());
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

    pub(super) fn preview(&self, destination: Destination) -> Option<&Track> {
        let (list, rank) = match destination {
            Destination::Visible(rank) => (self, rank),
            Destination::Catalog(rank) => (&self.context.as_ref()?.list, rank),
        };
        list.tracks.get(list.slot(rank)?)
    }

    pub(crate) fn move_to(&mut self, destination: Destination) -> bool {
        let rank = match destination {
            Destination::Visible(rank) => return self.move_to_rank(rank),
            Destination::Catalog(rank) => rank,
        };
        let Some(mut context) = self.context.take() else {
            return false;
        };
        let moved = context.list.move_to_rank(rank);
        if moved && let Some(track) = context.list.current() {
            if context.slot == Some(self.index) {
                self.tracks[self.index].clone_from(track);
            } else {
                self.insert_current(track.clone());
                context.slot = Some(self.index);
                context.boundary = Some(rank);
            }
        }
        self.context = Some(context);
        moved
    }
}
