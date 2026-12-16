use super::{Meta, buffer::Transfer};
use reqwest::{Response, Url};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::Duration;
use tokio::time::Instant;

pub(super) const PREFIX: usize = 1024 * 1024;
pub(super) const MIN_CAPTURE: usize = 64 * 1024;
const CAPACITY: usize = 5;
const MAX_BYTES: usize = 2 * super::MAX_RECORDING;
const MAX_AGE: Duration = Duration::from_secs(600);
const MAX_IDLE: Duration = Duration::from_secs(12);

#[derive(Clone, PartialEq)]
struct Key {
    provider: &'static str,
    url: Url,
}

#[derive(Clone)]
pub(in crate::core::engine) struct Clip {
    pub(super) meta: Meta,
    pub(super) bytes: Arc<Vec<u8>>,
}

impl Clip {
    pub fn complete(&self) -> bool {
        self.meta.length == Some(self.bytes.len() as u64)
    }
}

impl AsRef<[u8]> for Clip {
    fn as_ref(&self) -> &[u8] {
        &self.bytes
    }
}

struct Entry {
    key: Key,
    clip: Clip,
    expires: Instant,
}

pub(super) struct Staged {
    pub response: Response,
    pub pending: Vec<u8>,
}

pub(super) enum Prepared {
    Stream(Staged),
    Prefix(Meta, Vec<u8>),
}

struct Handoff {
    key: Key,
    prepared: Prepared,
    expires: Instant,
    _timer: Timer,
}

struct Timer(tokio::task::JoinHandle<()>);

impl Drop for Timer {
    fn drop(&mut self) {
        self.0.abort();
    }
}

#[derive(Default)]
struct State {
    clips: VecDeque<Entry>,
    loading: Option<(Key, Weak<Transfer>)>,
    staged: Option<Handoff>,
    generation: u64,
    handoff: u64,
}

impl State {
    fn save(&mut self, key: &Key, clip: Clip) {
        self.clips.retain(|entry| &entry.key != key);
        let mut bytes = clip.bytes.len();
        let keep = self
            .clips
            .iter()
            .take(CAPACITY - 1)
            .take_while(|entry| {
                bytes += entry.clip.bytes.len();
                bytes <= MAX_BYTES
            })
            .count();
        self.clips.truncate(keep);
        self.clips.push_front(Entry {
            key: key.clone(),
            clip,
            expires: Instant::now() + MAX_AGE,
        });
    }

    fn claim(&mut self, key: &Key) -> Option<Staged> {
        let staged = self.staged.take()?;
        if staged.key != *key || staged.expires <= Instant::now() {
            return None;
        }
        match staged.prepared {
            Prepared::Stream(stream) => Some(stream),
            Prepared::Prefix(meta, bytes) => {
                self.save(
                    key,
                    Clip {
                        meta,
                        bytes: bytes.into(),
                    },
                );
                None
            }
        }
    }
}

#[derive(Clone, Default)]
pub(super) struct Cache(Arc<Mutex<State>>);

#[derive(Clone)]
pub(super) struct Slot {
    cache: Cache,
    key: Key,
    generation: u64,
    handoff: u64,
}

impl Cache {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn slot(&self, provider: &'static str, url: Url) -> Slot {
        let state = self.state();
        Slot {
            cache: self.clone(),
            key: Key { provider, url },
            generation: state.generation,
            handoff: state.handoff,
        }
    }

    pub fn clear(&self) {
        let mut state = self.state();
        state.generation = state.generation.wrapping_add(1);
        state.clips.clear();
        state.loading = None;
        state.staged = None;
    }

    pub fn cancel_staged(&self) {
        let mut state = self.state();
        state.handoff = state.handoff.wrapping_add(1);
        state.loading = None;
        state.staged = None;
    }
}

impl Slot {
    pub fn provider(&self) -> &'static str {
        self.key.provider
    }

    pub fn url(&self) -> &Url {
        &self.key.url
    }

    pub fn cached(&self) -> Option<Clip> {
        let mut state = self.cache.state();
        let now = Instant::now();
        state
            .clips
            .retain(|entry| entry.clip.complete() || entry.expires > now);
        let index = state.clips.iter().position(|entry| entry.key == self.key)?;
        let entry = state.clips.remove(index)?;
        let clip = entry.clip.clone();
        state.clips.push_front(entry);
        Some(clip)
    }

    pub fn save(&self, clip: Clip) {
        let mut state = self.cache.state();
        if self.generation != state.generation {
            return;
        }
        state.save(&self.key, clip);
    }

    pub fn loading(&self) -> Option<Arc<Transfer>> {
        let state = self.cache.state();
        let (key, transfer) = state.loading.as_ref()?;
        (key == &self.key).then(|| transfer.upgrade()).flatten()
    }

    pub fn share(&self, transfer: &Arc<Transfer>) {
        let mut state = self.cache.state();
        if self.generation == state.generation && self.handoff == state.handoff {
            state.loading = Some((self.key.clone(), Arc::downgrade(transfer)));
        }
    }

    pub fn forget(&self) {
        self.cache
            .state()
            .clips
            .retain(|entry| entry.key != self.key);
    }

    pub fn staged(&self) -> bool {
        self.cache
            .state()
            .staged
            .as_ref()
            .is_some_and(|s| s.key == self.key && s.expires > Instant::now())
    }

    pub fn take_staged(&self) -> Option<Staged> {
        let mut state = self.cache.state();
        state.handoff = state.handoff.wrapping_add(1);
        state.claim(&self.key)
    }

    // Either the producer finishes the prefix or playback claims its current
    // length. Both operations transfer ownership while holding the same lock.
    pub fn append(&self, chunk: &[u8], target: usize) -> bool {
        let mut state = self.cache.state();
        if self.generation != state.generation || self.handoff != state.handoff {
            return false;
        }
        let Some(Handoff {
            prepared: Prepared::Prefix(_, bytes),
            ..
        }) = &mut state.staged
        else {
            return false;
        };
        let take = chunk.len().min(target - bytes.len());
        bytes.extend_from_slice(&chunk[..take]);
        if bytes.len() < target {
            return true;
        }
        state.claim(&self.key);
        false
    }

    pub fn discard(&self) {
        let mut state = self.cache.state();
        if self.generation == state.generation && self.handoff == state.handoff {
            state.staged = None;
        }
    }

    // A non-resumable stream can only be handed off intact, once. Never leave a
    // stalled connection open if the current track is paused or the queue changes.
    pub fn stage(&mut self, prepared: Prepared) -> bool {
        let mut state = self.cache.state();
        if self.generation != state.generation || self.handoff != state.handoff {
            return false;
        }
        state.handoff = state.handoff.wrapping_add(1);
        self.handoff = state.handoff;
        let weak = Arc::downgrade(&self.cache.0);
        let expires = Instant::now() + MAX_IDLE;
        let timer = tokio::spawn(async move {
            tokio::time::sleep_until(expires).await;
            if let Some(inner) = weak.upgrade() {
                let cache = Cache(inner);
                let mut state = cache.state();
                if state.staged.as_ref().is_some_and(|s| s.expires <= expires) {
                    state.staged = None;
                }
            }
        });
        state.staged = Some(Handoff {
            key: self.key.clone(),
            prepared,
            expires,
            _timer: Timer(timer),
        });
        true
    }
}
