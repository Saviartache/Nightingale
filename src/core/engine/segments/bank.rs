use super::buffer::{buffered, eligible};
use crate::core::Segments;
use std::sync::{Arc, Mutex};

#[derive(Debug)]
struct Entry {
    original: Segments,
    stream: Segments,
}

impl Entry {
    fn matches(&self, source: &Segments) -> bool {
        &self.original == source || &self.stream == source
    }
}

#[derive(Debug, Default)]
struct Slots {
    current: Option<Entry>,
    next: Option<Entry>,
}

/// Keep the current recording pinned while edits replace the queue's next item.
#[derive(Clone, Debug, Default)]
pub(in crate::core::engine) struct Bank(Arc<Mutex<Slots>>);

impl Bank {
    pub fn prepare(&self, source: Segments) -> Segments {
        self.bind(source, false)
    }

    pub fn activate(&self, source: Segments) -> Segments {
        self.bind(source, true)
    }

    fn bind(&self, source: Segments, activate: bool) -> Segments {
        if !eligible(&source) {
            return source;
        }
        let mut slots = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let Slots { current, next } = &mut *slots;
        if let Some(entry) = current.as_ref().filter(|e| e.matches(&source)) {
            return entry.stream.clone();
        }
        if let Some(entry) = next.as_ref().filter(|e| e.matches(&source)) {
            let stream = entry.stream.clone();
            if activate {
                std::mem::swap(current, next);
            }
            return stream;
        }
        let stream = buffered(source.clone());
        let slot = if activate { current } else { next };
        *slot = Some(Entry {
            original: source,
            stream: stream.clone(),
        });
        stream
    }

    #[cfg(any(test, feature = "desktop"))]
    pub fn cached(&self, source: &Segments) -> bool {
        let slots = self.0.lock().unwrap_or_else(|e| e.into_inner());
        slots
            .current
            .iter()
            .chain(&slots.next)
            .any(|entry| entry.matches(source) && super::complete(&entry.stream))
    }

    pub fn clear(&self) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = Slots::default();
    }
}
