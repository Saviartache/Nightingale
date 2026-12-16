use super::{Remote, buffer};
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
#[derive(Clone, Debug)]
pub(in crate::core::engine) struct Bank {
    slots: Arc<Mutex<Slots>>,
    remote: Remote,
}

#[cfg(test)]
impl Default for Bank {
    fn default() -> Self {
        Self::new(Remote::new(
            crate::network::client().unwrap(),
            Default::default(),
        ))
    }
}

impl Bank {
    pub fn new(remote: Remote) -> Self {
        Self {
            slots: Arc::default(),
            remote,
        }
    }

    pub fn prepare(&self, source: Segments) -> Segments {
        self.bind(source, false)
    }

    pub fn activate(&self, source: Segments) -> Segments {
        self.bind(source, true)
    }

    fn bind(&self, source: Segments, activate: bool) -> Segments {
        if !buffer::eligible(&source) && source.0.provider() != "youtube" {
            return source;
        }
        let mut slots = self.slots.lock().unwrap_or_else(|e| e.into_inner());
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
        let stream = buffer::buffered(source.clone(), &self.remote);
        let slot = if activate { current } else { next };
        *slot = Some(Entry {
            original: source,
            stream: stream.clone(),
        });
        stream
    }

    #[cfg(any(test, feature = "desktop"))]
    pub fn cached(&self, source: &Segments) -> bool {
        let slots = self.slots.lock().unwrap_or_else(|e| e.into_inner());
        slots
            .current
            .iter()
            .chain(&slots.next)
            .any(|entry| entry.matches(source) && super::complete(&entry.stream))
    }

    pub fn clear(&self) {
        *self.slots.lock().unwrap_or_else(|e| e.into_inner()) = Slots::default();
    }
}
