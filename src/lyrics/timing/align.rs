use crate::lyrics::matching::key;

const MAX_SPLIT_MS: u64 = 12_000;

struct Transcript {
    text: String,
    cues: Vec<(usize, u64)>,
    word_ends: Vec<usize>,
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
        let mut word_ends = Vec::new();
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
            for word in words.split_whitespace() {
                text.push_str(&key(word));
                word_ends.push(text.len());
            }
        }
        cues.push((text.len(), end));
        (!text.is_empty()).then_some(Self {
            text,
            cues,
            word_ends,
        })
    }

    fn match_line(&self, cursor: usize, words: &str) -> Option<usize> {
        let end = cursor + words.len();
        if !words.is_empty()
            && self.text[cursor..].starts_with(words)
            && self.word_ends.binary_search(&end).is_ok()
        {
            return Some(end);
        }
        // A spelling variant may cover several cues. Only compare at the
        // current position so a repeated phrase cannot skip ahead to a chorus.
        let next = self.cues.partition_point(|&(pos, _)| pos <= cursor);
        let &(stop, _) = self.cues[next..]
            .iter()
            .take(4)
            .min_by_key(|&&(pos, _)| pos.abs_diff(end))?;
        similar(words, &self.text[cursor..stop]).then_some(stop)
    }

    fn is_break(&self, cursor: usize) -> bool {
        let first = self.cues.partition_point(|&(pos, _)| pos < cursor);
        self.cues
            .get(first + 1)
            .is_some_and(|&(pos, _)| pos == cursor)
    }

    fn at(&self, offset: usize) -> Option<u64> {
        // A single LRC cue may span multiple lines on Genius. Blank cues
        // mark instrumental breaks and end the preceding interpolation.
        let next = self.cues.partition_point(|&(pos, _)| pos <= offset);
        let (start, time) = self.cues[next - 1];
        if offset == start {
            return Some(time);
        }
        let (stop, until) = self.cues[next];
        let span = until - time;
        (span <= MAX_SPLIT_MS)
            .then(|| time + span * (offset - start) as u64 / (stop - start) as u64)
    }
}

// Compare the longest common subsequence of short phrases so a spelling
// variant or a misplaced backing vocal still uses the original cue.
fn similar(words: &str, candidate: &str) -> bool {
    const MAX_LENGTH: usize = 128;
    let length = words.chars().count();
    let other_length = candidate.chars().count();
    let limit = length / 5;
    if !(8..=MAX_LENGTH).contains(&length) || length.abs_diff(other_length) > limit {
        return false;
    }
    let letters: Vec<_> = words.chars().collect();
    let mut row = [0; MAX_LENGTH + 1];
    for ch in candidate.chars() {
        let mut prev = 0;
        for (j, &other) in letters.iter().enumerate() {
            let common = if ch == other {
                prev + 1
            } else {
                row[j].max(row[j + 1])
            };
            prev = row[j + 1];
            row[j + 1] = common;
        }
    }
    row[length] + limit >= length.max(other_length)
}

pub(super) fn starts(lrc: &str, lines: &[String], end: u64) -> Option<Vec<u64>> {
    let timed = Transcript::read(lrc, end)?;
    let mut starts = Vec::with_capacity(lines.len());
    let mut cursor = 0;
    let mut matches = 0;
    for (index, line) in lines.iter().enumerate() {
        let words = key(line);
        let Some(stop) = timed.match_line(cursor, &words) else {
            // Only a single short ad-lib may be absent from the transcript.
            if index != starts.len() || words.chars().count() > 5 || timed.is_break(cursor) {
                return None;
            }
            continue;
        };
        let at = timed.at(cursor)?;
        if starts.len() < index {
            add_ad_lib(&mut starts, at)?;
        }
        if starts.last().is_some_and(|&prev| prev >= at) {
            return None;
        }
        starts.push(at);
        cursor = stop;
        matches += 1;
    }
    if matches * 2 <= lines.len() || cursor != timed.text.len() {
        return None;
    }
    if starts.len() < lines.len() {
        let last = *starts.last()?;
        add_ad_lib(&mut starts, end.min(last + 8_000))?;
    }
    Some(starts)
}

fn add_ad_lib(starts: &mut Vec<u64>, until: u64) -> Option<()> {
    let from = starts
        .last()
        .copied()
        .unwrap_or_else(|| until.saturating_sub(8_000));
    let span = until.checked_sub(from)?;
    if !(2..=MAX_SPLIT_MS).contains(&span) {
        return None;
    }
    starts.push(from + span / 2);
    Some(())
}
