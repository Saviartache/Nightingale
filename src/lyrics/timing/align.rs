use crate::lyrics::matching::key;

struct Transcript {
    text: String,
    cues: Vec<(usize, u64)>,
}

fn timestamp(value: &str) -> Option<u64> {
    let (minutes, rest) = value.split_once(':')?;
    let (seconds, fraction) = rest.split_once('.').unwrap_or((rest, ""));
    if minutes.len() > 2
        || seconds.len() != 2
        || fraction.len() > 3
        || ![minutes, seconds, fraction]
            .iter()
            .all(|s| s.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    let seconds = seconds.parse::<u64>().ok()?;
    let millis = match fraction.len() {
        0 => 0,
        n => fraction.parse::<u64>().ok()? * 10u64.pow(3 - n as u32),
    };
    let minutes = minutes.parse::<u64>().ok()?;
    (seconds < 60).then_some((minutes * 60 + seconds) * 1000 + millis)
}

impl Transcript {
    fn read(lrc: &str, end: u64) -> Option<Self> {
        if lrc.len() > 64 * 1024 {
            return None;
        }
        let mut text = String::new();
        let mut cues = Vec::new();
        for line in lrc.lines().map(str::trim).filter(|s| !s.is_empty()) {
            let (tag, words) = line.strip_prefix('[')?.split_once(']')?;
            if tag.starts_with(|c: char| c.is_ascii_alphabetic()) {
                continue;
            }
            let at = timestamp(tag)?;
            // The final silence marker may refer to a slightly longer master.
            if at >= end && words.trim().is_empty() {
                continue;
            }
            if at >= end || cues.last().is_some_and(|&(_, prev)| prev >= at) {
                return None;
            }
            if cues.len() >= 1500 {
                return None;
            }
            cues.push((text.len(), at));
            text.push_str(&key(words));
        }
        cues.push((text.len(), end));
        (!text.is_empty()).then_some(Self { text, cues })
    }

    fn at(&self, offset: usize) -> u64 {
        // A single LRC cue may span multiple lines on Genius. Blank cues
        // mark instrumental breaks and end the preceding interpolation.
        let next = self.cues.partition_point(|&(pos, _)| pos <= offset);
        let (start, time) = self.cues[next - 1];
        let (stop, until) = self.cues[next];
        let span = (until - time).min(10_000);
        time + span * (offset - start) as u64 / (stop - start) as u64
    }
}

pub(super) fn starts(lrc: &str, lines: &[String], end: u64) -> Option<Vec<u64>> {
    let timed = Transcript::read(lrc, end)?;
    let mut starts = Vec::with_capacity(lines.len());
    let mut cursor = 0;
    let mut matches = 0;
    let mut covered = 0;
    for (index, line) in lines.iter().enumerate() {
        let words = key(line);
        if words.is_empty() {
            continue;
        }
        // Bound the lookahead so a variant line cannot jump to a later chorus.
        let rest = &timed.text[cursor..];
        let window = &rest[..rest.floor_char_boundary((words.len() + 512).min(rest.len()))];
        let Some(skip) = window.find(&words) else {
            continue;
        };
        let at = timed.at(cursor + skip);
        interpolate(&mut starts, index, at)?;
        starts.push(at);
        cursor += skip + words.len();
        covered += words.len();
        matches += 1;
    }
    if matches * 2 < lines.len() || covered * 2 < timed.text.len() {
        return None;
    }
    let last = *starts.last()?;
    let tail = (lines.len() - starts.len()) as u64 + 1;
    interpolate(&mut starts, lines.len(), end.min(last + tail * 4000))?;
    Some(starts)
}

fn interpolate(starts: &mut Vec<u64>, to: usize, until: u64) -> Option<()> {
    let gaps = (to - starts.len()) as u64 + 1;
    let from = starts
        .last()
        .copied()
        .unwrap_or_else(|| until.saturating_sub(gaps * 4000));
    let span = until.checked_sub(from)?;
    if (gaps > 1 || !starts.is_empty()) && span < gaps {
        return None;
    }
    starts.extend((1..gaps).map(|i| from + i * span / gaps));
    Some(())
}
