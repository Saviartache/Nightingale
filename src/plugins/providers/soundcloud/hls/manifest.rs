use super::{INVALID, Url, allowed};
use std::time::Duration;

const MAX_FRAGMENTS: usize = 8192;

struct Part {
    url: Url,
    start_ms: u64,
}

pub(super) struct Manifest {
    init: Url,
    parts: Vec<Part>,
    pub(super) duration_ms: u64,
}

impl Manifest {
    pub(super) fn parse(base: &Url, text: &str, expected_ms: u64) -> Result<Self, String> {
        let mut lines = text.lines();
        if lines.next() != Some("#EXTM3U") {
            return Err(INVALID.into());
        }
        let mut state = Parser::default();
        for line in lines.filter(|line| !line.is_empty()) {
            if line.len() > 8192 || line.chars().any(char::is_control) || state.end {
                return Err(INVALID.into());
            }
            state.accept(base, line)?;
        }
        let duration_ms = state.elapsed.as_millis() as u64;
        if !state.end || state.pending.is_some() || state.parts.is_empty() {
            return Err(INVALID.into());
        }
        if expected_ms != 0 && duration_ms.abs_diff(expected_ms) > 2500 {
            return Err("Длительность потока SoundCloud не совпадает с записью".into());
        }
        Ok(Self {
            init: state.init.ok_or(INVALID)?,
            parts: state.parts,
            duration_ms,
        })
    }

    pub(super) fn count(&self) -> usize {
        self.parts.len() + 1
    }

    pub(super) fn url(&self, index: usize) -> Option<&Url> {
        match index {
            0 => Some(&self.init),
            n => self.parts.get(n - 1).map(|p| &p.url),
        }
    }

    pub(super) fn position(&self, ms: u64) -> (usize, u64) {
        // The init fragment occupies index zero. The first media part starts at 0 ms.
        let index = self.parts.partition_point(|part| part.start_ms <= ms);
        (index, self.parts[index - 1].start_ms)
    }
}

#[derive(Default)]
struct Parser {
    init: Option<Url>,
    parts: Vec<Part>,
    pending: Option<Duration>,
    elapsed: Duration,
    end: bool,
}

impl Parser {
    fn accept(&mut self, base: &Url, line: &str) -> Result<(), String> {
        if let Some(raw) = line.strip_prefix("#EXT-X-MAP:") {
            if self.init.is_some() || self.pending.is_some() {
                return Err(INVALID.into());
            }
            let uri = raw
                .strip_prefix("URI=\"")
                .and_then(|s| s.strip_suffix('"'))
                .filter(|s| !s.contains('"'))
                .ok_or(INVALID)?;
            self.init = Some(resolve(base, uri, ".mp4")?);
        } else if let Some(raw) = line.strip_prefix("#EXTINF:") {
            if self.pending.is_some() || self.init.is_none() {
                return Err(INVALID.into());
            }
            self.pending = Some(duration(raw).ok_or(INVALID)?);
        } else if line == "#EXT-X-ENDLIST" {
            self.end = true;
        } else if !line.starts_with('#') {
            self.push(base, line)?;
        } else if line.starts_with("#EXT") && !metadata(line) {
            return Err("Неподдерживаемый тип потока SoundCloud".into());
        }
        Ok(())
    }

    fn push(&mut self, base: &Url, raw: &str) -> Result<(), String> {
        let delta = self.pending.take().ok_or(INVALID)?;
        let url = resolve(base, raw, ".m4s")?;
        if self.parts.len() >= MAX_FRAGMENTS
            || self
                .parts
                .last()
                .is_some_and(|p| p.url.path() == url.path())
        {
            return Err(INVALID.into());
        }
        self.parts.push(Part {
            url,
            start_ms: self.elapsed.as_millis() as u64,
        });
        self.elapsed += delta;
        Ok(())
    }
}

fn duration(raw: &str) -> Option<Duration> {
    let (seconds, _) = raw.split_once(',')?;
    if seconds.len() > 16 || !seconds.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        return None;
    }
    let value = seconds.parse::<f64>().ok()?;
    (0.001..=60.0)
        .contains(&value)
        .then(|| Duration::from_secs_f64(value))
}

fn metadata(line: &str) -> bool {
    matches!(
        line,
        "#EXT-X-PLAYLIST-TYPE:VOD" | "#EXT-X-INDEPENDENT-SEGMENTS" | "#EXT-X-KEY:METHOD=NONE"
    ) || [
        "#EXT-X-VERSION:",
        "#EXT-X-TARGETDURATION:",
        "#EXT-X-MEDIA-SEQUENCE:",
        "#EXT-X-PROGRAM-DATE-TIME:",
        "#EXT-X-ALLOW-CACHE:",
    ]
    .iter()
    .any(|tag| line.starts_with(tag))
}

fn resolve(base: &Url, raw: &str, suffix: &str) -> Result<Url, String> {
    if raw.is_empty() || raw.contains([' ', '\\']) {
        return Err(INVALID.into());
    }
    let url = base.join(raw).map_err(|_| INVALID)?;
    fn directory(url: &Url) -> Option<&str> {
        url.path().rsplit_once('/').map(|(dir, _)| dir)
    }
    if !allowed(&url, suffix) || url.domain() != base.domain() || directory(base) != directory(&url)
    {
        return Err(INVALID.into());
    }
    Ok(url)
}
