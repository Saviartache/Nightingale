#[cfg(test)]
#[path = "../../tests/lyrics/sheet.rs"]
mod tests;

const TRANSITION_MS: u64 = 400;

#[derive(Clone, Debug, Default)]
pub(crate) struct Sheet {
    pub lines: Vec<String>,
}

pub(crate) struct Cue {
    pub current: Option<usize>,
    pub progress: f32,
    pub animate: bool,
}

impl From<&str> for Sheet {
    fn from(text: &str) -> Self {
        let lines = text
            .lines()
            .map(str::trim)
            .filter(|line| !(line.is_empty() || line.starts_with('[') && line.ends_with(']')))
            .map(str::to_owned)
            .collect();
        Self { lines }
    }
}

impl Sheet {
    pub fn at(&self, position: u64, timestamps: Option<&[u64]>) -> Cue {
        if let Some(times) = timestamps.filter(|times| times.len() == self.lines.len()) {
            return cue(position, times);
        }
        Cue {
            current: (!self.lines.is_empty()).then_some(0),
            progress: 0.,
            animate: false,
        }
    }
}

fn cue(position: u64, offsets: &[u64]) -> Cue {
    let next = offsets.partition_point(|&offset| offset <= position);
    let current = next.checked_sub(1);
    let Some(&start) = offsets.get(next) else {
        return Cue {
            current,
            progress: 0.0,
            animate: false,
        };
    };
    let previous = current.map_or(0, |i| offsets[i]);
    let fade = (start.saturating_sub(previous) / 2).clamp(1, TRANSITION_MS);
    let left = start - position;
    Cue {
        current,
        progress: 1.0 - left.min(fade) as f32 / fade as f32,
        animate: left <= fade + crate::core::engine::POSITION_INTERVAL_MS,
    }
}
