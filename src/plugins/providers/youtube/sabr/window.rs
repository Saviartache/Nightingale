use super::{UNAVAILABLE, abr, ump};
use crate::core::Chunk;

const INVALID: &str = "YouTube вернул несогласованные фрагменты аудио";

/// Keep the initialization segment for decoder restarts, and a single response
/// of media. A seek may estimate time, but never estimates the byte offset.
#[derive(Default)]
pub(super) struct Window {
    init: Option<Chunk>,
    chunks: Vec<Chunk>,
    range: Option<abr::Buffered>,
}

impl Window {
    pub fn get(&self, position: u64, size: u64) -> Option<Chunk> {
        self.init
            .iter()
            .chain(&self.chunks)
            .find(|c| c.index(position, size).is_some())
            .cloned()
    }

    fn end(&self) -> u64 {
        self.chunks
            .last()
            .or(self.init.as_ref())
            .map_or(0, |c| c.offset + c.data.len() as u64)
    }

    pub fn request(&self, position: u64, size: u64, duration: u64) -> (u64, abr::State) {
        let Some(init) = &self.init else {
            return (0, abr::State::Initial);
        };
        let start = init.data.len() as u64;
        if position == start {
            return (0, abr::State::Initialized);
        }
        let estimate =
            |bytes| (u128::from(bytes) * duration as u128 / (size - start) as u128) as u64;
        let mut time = estimate(position - start);
        if let Some(range) = self.range {
            if position == self.end() {
                return (
                    range.start_ms + range.duration_ms,
                    abr::State::Buffered(range),
                );
            }
            if let Some(first) = self.chunks.first()
                && position < first.offset
            {
                time = range
                    .start_ms
                    .saturating_sub(estimate(first.offset - position).max(1));
            }
        }
        (time, abr::State::Initialized)
    }

    pub fn replace(&mut self, mut parts: Vec<ump::Segment>, size: u64) -> Result<(), String> {
        if parts.is_empty() || parts.len() > 1024 {
            return Err(UNAVAILABLE.into());
        }
        parts.sort_unstable_by_key(|s| (!s.init, s.sequence));
        let mut next = Self {
            init: self.init.clone(),
            ..Default::default()
        };
        for part in parts {
            if part.bytes.is_empty() || part.bytes.len() as u64 > size {
                return Err(INVALID.into());
            }
            if part.init {
                if part.offset.unwrap_or_default() != 0
                    || part.bytes.len() > 1024 * 1024
                    || next.init.as_ref().is_some_and(|c| *c.data != part.bytes)
                {
                    return Err(INVALID.into());
                }
                next.init = Some(Chunk {
                    offset: 0,
                    data: part.bytes.into(),
                });
            } else {
                next.append(part, size, self)?;
            }
        }
        if next.chunks.is_empty() && self.init.is_some() {
            return Err(UNAVAILABLE.into());
        }
        *self = next;
        Ok(())
    }

    fn append(&mut self, part: ump::Segment, size: u64, previous: &Self) -> Result<(), String> {
        let header = self.init.as_ref().ok_or(INVALID)?.data.len() as u64;
        let seq = u32::try_from(part.sequence).map_err(|_| INVALID)?;
        let start = part.start_ms.unwrap_or_default();
        let end = start
            .checked_add(part.duration_ms.filter(|n| *n > 0).ok_or(INVALID)?)
            .filter(|t| *t <= i64::MAX as u64)
            .ok_or(INVALID)?;
        let expected = if let Some(range) = self.range {
            if range.last_segment.checked_add(1) != Some(seq)
                || start.abs_diff(range.start_ms + range.duration_ms) > 1
            {
                return Err(INVALID.into());
            }
            self.end()
        } else if start == 0 && seq <= 1 {
            header
        } else if previous.range.is_some_and(|r| {
            r.last_segment.checked_add(1) == Some(seq)
                && start.abs_diff(r.start_ms + r.duration_ms) <= 1
        }) {
            previous.end()
        } else {
            part.offset.filter(|n| *n >= header).ok_or(INVALID)?
        };
        if part.offset.is_some_and(|n| n != expected) || expected > size - part.bytes.len() as u64 {
            return Err(INVALID.into());
        }
        let range = self.range.get_or_insert(abr::Buffered {
            first_segment: seq,
            last_segment: seq,
            start_ms: start,
            duration_ms: end - start,
        });
        range.last_segment = seq;
        range.duration_ms = end - range.start_ms;
        self.chunks.push(Chunk {
            offset: expected,
            data: part.bytes.into(),
        });
        Ok(())
    }
}
