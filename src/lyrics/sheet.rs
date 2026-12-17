#[cfg(test)]
#[path = "../../tests/lyrics/sheet.rs"]
mod tests;

const TRANSITION_MS: u64 = 400;

#[derive(Clone, Debug, Default)]
pub(crate) struct Sheet {
    pub lines: Vec<String>,
    offsets: Vec<u64>,
    total: u64,
}

pub(crate) struct Cue {
    pub current: Option<usize>,
    pub progress: f32,
    pub animate: bool,
}

impl From<&str> for Sheet {
    fn from(text: &str) -> Self {
        let mut sheet = Self::default();
        let mut new_section = false;
        for line in text.lines().map(str::trim) {
            if line.is_empty() || line.starts_with('[') && line.ends_with(']') {
                new_section = true;
                continue;
            }
            if new_section && !sheet.lines.is_empty() {
                sheet.total += 10;
            }
            new_section = false;
            sheet.offsets.push(sheet.total);
            sheet.lines.push(line.to_owned());
            // A short line still occupies a beat. Cap outliers and allow a pause between verses.
            let letters = line
                .chars()
                .filter(|c| c.is_alphanumeric())
                .take(48)
                .count();
            sheet.total += 12 + letters as u64;
        }
        sheet
    }
}

impl Sheet {
    pub fn at(&self, position: u64, duration: u64, timestamps: Option<&[u64]>) -> Cue {
        if let Some(times) = timestamps.filter(|times| times.len() == self.lines.len()) {
            return cue(position, times, |ms| ms);
        }
        let duration = if duration == 0 {
            self.lines.len() as u64 * 3_500
        } else {
            duration
        };
        cue(position, &self.offsets, |offset| {
            (u128::from(duration) * u128::from(offset) / u128::from(self.total)) as u64
        })
    }
}

fn cue(position: u64, offsets: &[u64], ms: impl Fn(u64) -> u64) -> Cue {
    let next = offsets.partition_point(|&offset| ms(offset) <= position);
    let current = next.checked_sub(1);
    let Some(&offset) = offsets.get(next) else {
        return Cue {
            current,
            progress: 0.0,
            animate: false,
        };
    };
    let start = ms(offset);
    let previous = current.map_or(0, |i| ms(offsets[i]));
    let fade = (start.saturating_sub(previous) / 2).clamp(1, TRANSITION_MS);
    let left = start - position;
    Cue {
        current,
        progress: 1.0 - left.min(fade) as f32 / fade as f32,
        animate: left <= fade + crate::core::engine::POSITION_INTERVAL_MS,
    }
}
