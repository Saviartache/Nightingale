use std::io::{Cursor, Read, Take};
use std::sync::Arc;
use std::time::Duration;

pub(super) struct Header {
    pub data: Take<Cursor<Arc<[u8]>>>,
    pub skipped: u64,
}

// Only use a complete, flat MP4 segment index. Other layouts keep the
// decoder's ordinary seek path, without estimating offsets from bitrate.
pub(super) struct Target {
    init_len: u64,
    pub offset: u64,
    pub origin: Duration,
}

impl Target {
    pub fn header(&self, prefix: Arc<[u8]>) -> Header {
        Header {
            data: Cursor::new(prefix).take(self.init_len),
            skipped: self.offset - self.init_len,
        }
    }
}

fn word(bytes: &[u8]) -> Option<u32> {
    Some(u32::from_be_bytes(*bytes.first_chunk()?))
}

fn atom<'a>(input: &mut &'a [u8], kind: &[u8; 4]) -> Option<&'a [u8]> {
    let len = word(input)? as usize;
    if input.get(4..8)? != kind || len < 8 {
        return None;
    }
    let (data, rest) = input.split_at_checked(len)?;
    *input = rest;
    Some(&data[8..])
}

// A fragment with an absolute base-data-offset cannot be moved next to the header.
pub(super) fn relocatable(mut bytes: &[u8]) -> bool {
    let Some(mut moof) = atom(&mut bytes, b"moof") else {
        return false;
    };
    if atom(&mut moof, b"mfhd").is_none() {
        return false;
    }
    atom(&mut moof, b"traf")
        .and_then(|mut traf| atom(&mut traf, b"tfhd"))
        .and_then(word)
        .is_some_and(|flags| flags & 1 == 0)
        && moof.is_empty()
}

pub(super) fn target(prefix: &[u8], size: u64, ms: u64) -> Option<Target> {
    let mut input = prefix;
    atom(&mut input, b"ftyp")?;
    atom(&mut input, b"moov")?;
    let init_len = (prefix.len() - input.len()) as u64;
    let index = atom(&mut input, b"sidx")?;
    let first = (prefix.len() - input.len()) as u64;
    let header = match word(index)? {
        0 => 20,
        0x0100_0000 => 28,
        _ => return None,
    };
    let scale = u64::from(word(index.get(8..)?)?);
    // Both earliest presentation time and first byte offset must be zero.
    if scale == 0 || index.get(12..header)?.iter().any(|&v| v != 0) {
        return None;
    }
    let count = word(index.get(header..)?)? as usize;
    let (entries, rest) = index.get(header + 4..)?.as_chunks::<12>();
    if count > u16::MAX as usize || entries.len() != count || !rest.is_empty() {
        return None;
    }
    let ticks = ms.checked_mul(scale)? / 1000;
    let mut start = 0u64;
    let mut offset = first;
    let mut selected = None;
    for entry in entries {
        let length = word(entry)?;
        let duration = u64::from(word(&entry[4..])?);
        if !(16..=0x7fff_ffff).contains(&length) || duration == 0 {
            return None;
        }
        let end = start + duration;
        if (start..end).contains(&ticks)
            && start != 0
            && matches!(word(&entry[8..])?, 0x9000_0000 | 0xa000_0000)
        {
            // Rounding down to milliseconds can seek beyond the last audio frame.
            let nanos = ((start % scale) * 1_000_000_000).div_ceil(scale);
            selected = Some(Target {
                init_len,
                offset,
                origin: Duration::from_secs(start / scale) + Duration::from_nanos(nanos),
            });
        }
        offset += u64::from(length);
        start = end;
    }
    selected.filter(|_| offset == size)
}
