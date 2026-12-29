use crate::downloads::{CAPACITY, Progress, Status};
use std::collections::{BTreeMap, HashMap};

/// Display order of the downloads page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::app) enum Group {
    Running,
    Failed,
    Retrying,
    Queued,
    Paused,
    Complete,
}

impl Group {
    pub(in crate::app) const ALL: [Self; 6] = [
        Self::Running,
        Self::Failed,
        Self::Retrying,
        Self::Queued,
        Self::Paused,
        Self::Complete,
    ];

    fn of(status: &Status) -> Self {
        match status {
            Status::Running => Self::Running,
            Status::Failed(_) => Self::Failed,
            Status::Retrying(..) => Self::Retrying,
            Status::Queued => Self::Queued,
            Status::Paused => Self::Paused,
            Status::Complete => Self::Complete,
        }
    }
}

type Key = (Group, u64);

/// Downloads sorted by state. A download keeps its place among others in the same state.
#[derive(Default)]
pub(in crate::app) struct List {
    rows: BTreeMap<Key, Progress>,
    keys: HashMap<String, Key>,
    counts: [usize; Group::ALL.len()],
    next: u64,
}

impl List {
    pub(in crate::app) fn insert(&mut self, progress: Progress) {
        let group = Group::of(&progress.status);
        let order = match self.keys.get(&progress.id) {
            Some(&key) if key.0 == group => {
                self.rows.insert(key, progress);
                return;
            }
            Some(&(_, order)) => {
                self.remove(&progress.id);
                order
            }
            None => {
                if self.rows.len() >= CAPACITY {
                    self.clear_complete();
                }
                self.next += 1;
                self.next
            }
        };
        self.counts[group as usize] += 1;
        self.keys.insert(progress.id.clone(), (group, order));
        self.rows.insert((group, order), progress);
    }

    pub(in crate::app) fn remove(&mut self, id: &str) {
        if let Some(key) = self.keys.remove(id) {
            self.counts[key.0 as usize] -= 1;
            self.rows.remove(&key);
        }
    }

    pub(in crate::app) fn clear_complete(&mut self) {
        for progress in self.rows.split_off(&(Group::Complete, 0)).values() {
            self.keys.remove(&progress.id);
        }
        self.counts[Group::Complete as usize] = 0;
    }

    pub(in crate::app) fn values(&self) -> impl Iterator<Item = &Progress> {
        self.rows.values()
    }

    pub(in crate::app) fn len(&self) -> usize {
        self.rows.len()
    }

    pub(in crate::app) fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub(in crate::app) fn count(&self, group: Group) -> usize {
        self.counts[group as usize]
    }

    /// Downloads that proceed without user action.
    pub(in crate::app) fn active(&self) -> usize {
        self.count(Group::Running) + self.count(Group::Retrying) + self.count(Group::Queued)
    }

    /// Whether adding this track again would change nothing.
    pub(super) fn pending(&self, id: &str) -> bool {
        self.keys
            .get(id)
            .is_some_and(|(group, _)| !matches!(group, Group::Failed | Group::Complete))
    }
}
