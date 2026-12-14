//! UMP framing and the uncompressed AAC subset of the SABR media headers.
//! Field numbers: https://github.com/LuanRT/googlevideo/tree/main/protos/video_streaming

use std::collections::BTreeMap;

#[cfg(test)]
#[path = "../../../../tests/plugins/providers/ump.rs"]
mod tests;

const INVALID: &str = "Повреждён поток UMP YouTube";
const PROTECTED: &str = "YouTube требует подтверждения доступа к потоку";
const LIMIT: usize = 8 * 1024 * 1024;
const MEDIA_HEADER: u32 = 20;
const MEDIA: u32 = 21;
const MEDIA_END: u32 = 22;
const SABR_REDIRECT: u32 = 43;
const SABR_ERROR: u32 = 44;
const STREAM_PROTECTION_STATUS: u32 = 58;
const ENCRYPTED_MEDIA: u32 = 12;

#[derive(Debug, Default, PartialEq)]
pub(super) struct Segment {
    pub sequence: u64,
    pub bytes: Vec<u8>,
    pub offset: Option<u64>,
    pub init: bool,
    pub start_ms: Option<u64>,
    pub duration_ms: Option<u64>,
}

struct Pending {
    segment: Segment,
    length: Option<u64>,
}

#[derive(Default)]
pub(super) struct Parser<'a> {
    recording: Option<(&'a str, u64)>,
    pending: Vec<u8>,
    active: BTreeMap<u8, Pending>,
    buffered: usize,
    count: usize,
    redirect: Option<String>,
    failed: bool,
}

impl<'a> Parser<'a> {
    pub(super) fn for_track(id: &'a str, modified: u64) -> Self {
        Self {
            recording: Some((id, modified)),
            ..Self::default()
        }
    }

    pub(super) fn push(&mut self, chunk: &[u8]) -> Result<Vec<Segment>, String> {
        if self.failed || chunk.len() > LIMIT - self.pending.len() {
            self.failed = true;
            return Err(INVALID.into());
        }
        self.failed = true;
        let mut pending = std::mem::take(&mut self.pending);
        let data = if pending.is_empty() {
            chunk
        } else {
            pending.extend_from_slice(chunk);
            &pending
        };
        let mut input = data;
        let mut output = Vec::new();
        while let Some((kind, body, rest)) = frame(input)? {
            self.consume(kind, body, &mut output)?;
            input = rest;
        }
        let consumed = data.len() - input.len();
        if pending.is_empty() {
            pending.extend_from_slice(&chunk[consumed..]);
        } else if consumed != 0 {
            pending.drain(..consumed);
        }
        self.pending = pending;
        self.failed = false;
        Ok(output)
    }

    pub(super) fn finish(&self) -> Result<(), String> {
        if self.failed || !self.pending.is_empty() || !self.active.is_empty() {
            return Err(INVALID.into());
        }
        Ok(())
    }

    pub(super) fn redirect(&self) -> Option<&str> {
        self.redirect.as_deref()
    }

    fn consume(&mut self, kind: u32, body: &[u8], output: &mut Vec<Segment>) -> Result<(), String> {
        match kind {
            MEDIA_HEADER => {
                let (id, segment) = header(body, self.recording)?;
                if self.active.contains_key(&id) {
                    return Err(INVALID.into());
                }
                if let Some(segment) = segment {
                    self.count += 1;
                    if self.count > 1024 {
                        return Err(INVALID.into());
                    }
                    self.active.insert(id, segment);
                }
            }
            MEDIA => {
                let (id, bytes) = body.split_first().ok_or(INVALID)?;
                if let Some(current) = self.active.get_mut(id) {
                    self.buffered += bytes.len();
                    if self.buffered > LIMIT {
                        return Err(INVALID.into());
                    }
                    current.segment.bytes.extend_from_slice(bytes);
                }
            }
            MEDIA_END => {
                let id = body.first().ok_or(INVALID)?;
                if let Some(current) = self.active.remove(id) {
                    let size = current.segment.bytes.len();
                    if size == 0 || current.length.is_some_and(|n| n != size as u64) {
                        return Err(INVALID.into());
                    }
                    self.buffered -= size;
                    output.push(current.segment);
                }
            }
            STREAM_PROTECTION_STATUS => {
                if Message::parse(body)?.ints[1].unwrap_or_default() > 1 {
                    return Err(PROTECTED.into());
                }
            }
            ENCRYPTED_MEDIA => return Err(PROTECTED.into()),
            SABR_ERROR => {
                let code = Message::parse(body)?.ints[2].unwrap_or_default();
                return Err(format!("YouTube отклонил запрос SABR (код {code})"));
            }
            SABR_REDIRECT => {
                let raw = Message::parse(body)?.bytes[1].ok_or(INVALID)?;
                let url = std::str::from_utf8(raw).map_err(|_| INVALID)?;
                if self.redirect.is_some() || super::stream::cdn(url).is_none() {
                    return Err(INVALID.into());
                }
                self.redirect = Some(url.into());
            }
            _ => {}
        }
        Ok(())
    }
}

fn header(body: &[u8], recording: Option<(&str, u64)>) -> Result<(u8, Option<Pending>), String> {
    let message = Message::parse(body)?;
    let n = message.ints;
    let id = u8::try_from(n[1].unwrap_or_default()).map_err(|_| INVALID)?;
    let format = Message::parse(message.bytes[13].unwrap_or_default())?.ints;
    if n[3].or(format[1]) != Some(140) || format[1].is_some_and(|itag| itag != 140) {
        return Ok((id, None));
    }
    if let Some((video, modified)) = recording
        && (message.bytes[2].is_some_and(|value| value != video.as_bytes())
            || n[4].is_some_and(|v| v != modified)
            || format[2].is_some_and(|v| v != modified))
    {
        return Err(INVALID.into());
    }
    if n[7].unwrap_or_default() != 0 {
        return Err("Сжатый поток UMP не поддерживается".into());
    }
    let time = Message::parse(message.bytes[15].unwrap_or_default())?.ints;
    let millis = |ticks: Option<u64>| ticks?.checked_mul(1000)?.checked_div(time[3]?);
    let relative = n[17].unwrap_or_default();
    let offset = n[6]
        .map(|start| start.checked_add(relative).ok_or(INVALID))
        .transpose()?;
    let length = n[18]
        .filter(|&v| v != 0)
        .or_else(|| n[14].filter(|&v| v != 0));
    if length.is_some_and(|n| n > LIMIT as u64) {
        return Err(INVALID.into());
    }
    let segment = Segment {
        sequence: n[9].unwrap_or_default(),
        offset,
        init: n[8] == Some(1),
        start_ms: n[11].or_else(|| millis(time[1])),
        duration_ms: n[12].or_else(|| millis(time[2])),
        bytes: Vec::new(),
    };
    Ok((id, Some(Pending { segment, length })))
}

type Frame<'a> = (u32, &'a [u8], &'a [u8]);

fn frame(mut data: &[u8]) -> Result<Option<Frame<'_>>, String> {
    let Some(kind) = ump_int(&mut data) else {
        return Ok(None);
    };
    let Some(size) = ump_int(&mut data) else {
        return Ok(None);
    };
    if size as usize > LIMIT - 10 {
        return Err(INVALID.into());
    }
    Ok(data
        .split_at_checked(size as usize)
        .map(|(body, rest)| (kind, body, rest)))
}

// UMP prefixes count trailing bytes with leading ones. The fifth form
// carries a complete little-endian u32 after its prefix.
fn ump_int(input: &mut &[u8]) -> Option<u32> {
    let (&first, rest) = input.split_first()?;
    let count = first.leading_ones().min(4) as usize;
    let (tail, next) = rest.split_at_checked(count)?;
    *input = next;
    if count == 4 {
        return Some(u32::from_le_bytes(tail.try_into().ok()?));
    }
    let mut value = u32::from(first & (0x7f >> count));
    for (i, &byte) in tail.iter().enumerate() {
        value |= u32::from(byte) << (7 - count + i * 8);
    }
    Some(value)
}

// Only retain borrowed fields through MediaHeader.partial_bytes_to_return.
#[derive(Default)]
struct Message<'a> {
    ints: [Option<u64>; 19],
    bytes: [Option<&'a [u8]>; 19],
}

impl<'a> Message<'a> {
    fn parse(mut input: &'a [u8]) -> Result<Self, String> {
        let mut fields = Self::default();
        while !input.is_empty() {
            let key = u32::try_from(varint(&mut input)?).map_err(|_| INVALID)?;
            let index = (key >> 3) as usize;
            if index == 0 {
                return Err(INVALID.into());
            }
            match key & 7 {
                0 => {
                    let value = varint(&mut input)?;
                    if let Some(slot) = fields.ints.get_mut(index) {
                        *slot = Some(value);
                    }
                }
                2 => {
                    let len = usize::try_from(varint(&mut input)?).map_err(|_| INVALID)?;
                    let (value, rest) = input.split_at_checked(len).ok_or(INVALID)?;
                    input = rest;
                    if let Some(slot) = fields.bytes.get_mut(index) {
                        *slot = Some(value);
                    }
                }
                1 => input = input.get(8..).ok_or(INVALID)?,
                5 => input = input.get(4..).ok_or(INVALID)?,
                _ => return Err(INVALID.into()),
            }
        }
        Ok(fields)
    }
}

fn varint(input: &mut &[u8]) -> Result<u64, String> {
    let mut value = 0;
    for shift in (0..=63).step_by(7) {
        let (&byte, rest) = input.split_first().ok_or(INVALID)?;
        *input = rest;
        if shift == 63 && byte > 1 {
            break;
        }
        value |= u64::from(byte & 0x7f) << shift;
        if byte < 128 {
            return Ok(value);
        }
    }
    Err(INVALID.into())
}
