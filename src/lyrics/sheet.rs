#[cfg(test)]
#[path = "../../tests/lyrics/sheet.rs"]
mod tests;

#[derive(Clone, Debug, Default)]
pub(crate) struct Sheet {
    pub lines: Vec<String>,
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
    pub fn line_at(&self, position: u64, timestamps: Option<&[u64]>) -> Option<usize> {
        timestamps
            .filter(|times| times.len() == self.lines.len())?
            .partition_point(|&start| start <= position)
            .checked_sub(1)
    }
}
