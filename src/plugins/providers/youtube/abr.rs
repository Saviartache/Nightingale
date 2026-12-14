//! Audio subset of the SABR VideoPlaybackAbrRequest wire format.
//! Field numbers: https://github.com/LuanRT/googlevideo/tree/main/protos/video_streaming

#[cfg(test)]
#[path = "../../../../tests/plugins/providers/abr.rs"]
mod tests;

const AUDIO_ONLY: u64 = 1;
const MAX_CONFIG: usize = 64 * 1024;
const MAX_VERSION: usize = 128;

#[derive(Clone, Copy)]
pub(super) enum State {
    Initial,
    Initialized,
    Buffered(Buffered),
}

#[derive(Clone, Copy)]
pub(super) struct Buffered {
    pub start_ms: u64,
    pub duration_ms: u64,
    pub first_segment: u32,
    pub last_segment: u32,
}

impl Buffered {
    fn valid(self) -> bool {
        self.first_segment <= self.last_segment
            && self.last_segment <= i32::MAX as u32
            && self.duration_ms > 0
            && self
                .start_ms
                .checked_add(self.duration_ms)
                .is_some_and(|end| end <= i64::MAX as u64)
    }

    fn encode(self, format: &[u8], range: &mut Vec<u8>) {
        bytes(range, 1, format);
        number(range, 2, self.start_ms);
        number(range, 3, self.duration_ms);
        number(range, 4, self.first_segment.into());
        number(range, 5, self.last_segment.into());
    }
}

/// The configuration is the decoded videoPlaybackUstreamerConfig from the same
/// public player response as the format. A zero last_modified means absent.
pub(super) fn audio(
    itag: u32,
    last_modified: u64,
    client_name: u32,
    client_version: &str,
    player_time_ms: u64,
    config: &[u8],
    state: State,
) -> Result<Vec<u8>, String> {
    let ids = 1..=i32::MAX as u32;
    if !ids.contains(&itag)
        || !ids.contains(&client_name)
        || !(1..=MAX_VERSION).contains(&client_version.len())
        || !client_version.bytes().all(|c| c.is_ascii_graphic())
        || !(1..=MAX_CONFIG).contains(&config.len())
        || player_time_ms > i64::MAX as u64
        || matches!(state, State::Buffered(range) if !range.valid())
    {
        return Err("Некорректные параметры аудиопотока YouTube SABR".into());
    }

    let mut request = Vec::with_capacity(config.len() + client_version.len() + 160);
    let mut section = Vec::with_capacity(64 + client_version.len());
    let mut item = Vec::with_capacity(16 + client_version.len());

    // ClientAbrState.player_time_ms is the current position, distinct from
    // VideoPlaybackAbrRequest.media_start_time_ms.
    number(&mut section, 28, player_time_ms);
    number(&mut section, 40, AUDIO_ONLY);
    bytes(&mut request, 1, &section);
    section.clear();

    number(&mut item, 1, itag.into());
    if last_modified != 0 {
        number(&mut item, 2, last_modified);
    }
    if !matches!(state, State::Initial) {
        bytes(&mut request, 2, &item);
    }
    if let State::Buffered(range) = state {
        range.encode(&item, &mut section);
        bytes(&mut request, 3, &section);
        section.clear();
    }
    bytes(&mut request, 5, config);
    bytes(&mut request, 16, &item);

    // StreamerContext.client_info
    item.clear();
    number(&mut item, 16, client_name.into());
    bytes(&mut item, 17, client_version.as_bytes());
    bytes(&mut section, 1, &item);
    bytes(&mut request, 19, &section);
    Ok(request)
}

fn number(out: &mut Vec<u8>, field: u8, value: u64) {
    varint(out, u64::from(field) << 3);
    varint(out, value);
}

fn bytes(out: &mut Vec<u8>, field: u8, value: &[u8]) {
    varint(out, (u64::from(field) << 3) | 2);
    varint(out, value.len() as u64);
    out.extend_from_slice(value);
}

fn varint(out: &mut Vec<u8>, mut value: u64) {
    while value >= 128 {
        out.push(value as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}
