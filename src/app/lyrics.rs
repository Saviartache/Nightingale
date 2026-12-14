use crate::core::Track;
use crate::core::engine::LocalMedia;
use crate::storage::Storage;
use lofty::config::ParseOptions;
use lofty::prelude::{ItemKey, TaggedFileExt};
use lofty::probe::Probe;
use std::io::BufReader;
use std::sync::Arc;

#[cfg(test)]
#[path = "../../tests/app/lyrics.rs"]
mod tests;

const MAX_BYTES: usize = 128 * 1024;
const MAX_LINES: usize = 1024;
const TOO_LONG: &str = "Слишком большой текст для отображения";

#[derive(Debug)]
pub(crate) struct Line {
    pub text: String,
    pub start_ms: Option<u64>,
}

pub(super) fn active(lines: &[Line], position_ms: u64) -> Option<usize> {
    lines
        .partition_point(|line| line.start_ms.is_some_and(|start| start <= position_ms))
        .checked_sub(1)
}

pub(super) async fn load(
    storage: Storage,
    client: reqwest::Client,
    mut track: Track,
    online: bool,
) -> Result<Arc<[Line]>, String> {
    if let Some(path) = track.local_path.take() {
        let lines = tokio::task::spawn_blocking(move || embedded(&storage, &path))
            .await
            .map_err(|_| "Не удалось прочитать текст из файла")??;
        if !lines.is_empty() {
            return Ok(lines.into());
        }
    }
    #[cfg(feature = "youtube")]
    if online && track.provider == "youtube" {
        use crate::plugins::providers::YouTubeMusicProvider;
        let captions = YouTubeMusicProvider::captions(&client, &track).await?;
        let mut lines = Lines::default();
        for (start, text) in captions {
            lines.push(text, Some(start))?;
        }
        return Ok(lines.items.into());
    }
    #[cfg(not(feature = "youtube"))]
    let _ = (client, online);
    Ok(Arc::default())
}

fn embedded(storage: &Storage, path: &str) -> Result<Vec<Line>, String> {
    let file = storage.open_audio(path)?;
    let options = ParseOptions::new()
        .read_properties(false)
        .read_cover_art(false);
    let tags = Probe::new(BufReader::new(file))
        .options(options)
        .guess_file_type()
        .map_err(|_| "Не удалось определить формат файла")?
        .read()
        .map_err(|_| "Не удалось прочитать теги трека")?;
    for key in [ItemKey::Lyrics, ItemKey::UnsyncLyrics] {
        let mut values = tags.tags().iter().flat_map(|tag| tag.get_strings(key));
        if let Some(value) = values.find(|text| !text.trim().is_empty()) {
            return parse(value);
        }
    }
    Ok(Vec::new())
}

#[derive(Default)]
struct Lines {
    items: Vec<Line>,
    bytes: usize,
}

impl Lines {
    fn push(&mut self, text: impl Into<String>, start_ms: Option<u64>) -> Result<(), String> {
        let text = text.into();
        if text.len() > 4096 || self.bytes + text.len() > MAX_BYTES || self.items.len() >= MAX_LINES
        {
            return Err(TOO_LONG.into());
        }
        self.bytes += text.len();
        self.items.push(Line { text, start_ms });
        Ok(())
    }
}

fn parse(text: &str) -> Result<Vec<Line>, String> {
    if text.len() > MAX_BYTES {
        return Err(TOO_LONG.into());
    }
    let rows = text
        .trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let offset = rows
        .clone()
        .find_map(|s| {
            s.strip_prefix("[offset:")?
                .strip_suffix(']')?
                .trim()
                .parse::<i32>()
                .ok()
        })
        .unwrap_or_default();
    let mut lines = Lines::default();
    let mut times = Vec::new();
    for mut row in rows.clone() {
        while let Some((tag, rest)) = row.strip_prefix('[').and_then(|s| s.split_once(']'))
            && let Some(start) = timestamp(tag)
        {
            if times.len() >= MAX_LINES {
                return Err(TOO_LONG.into());
            }
            times.push(start.saturating_add_signed(-i64::from(offset)));
            row = rest.trim_start();
        }
        if !row.is_empty() {
            for &start in &times {
                lines.push(row, Some(start))?;
            }
        }
        times.clear();
    }
    if lines.items.is_empty() {
        for row in rows {
            lines.push(row, None)?;
        }
    } else {
        lines.items.sort_by_key(|line| line.start_ms);
    }
    Ok(lines.items)
}

fn timestamp(tag: &str) -> Option<u64> {
    let (minutes, rest) = tag.split_once(':')?;
    let (seconds, fraction) = rest.split_once('.').unwrap_or((rest, ""));
    if minutes.len() > 4
        || seconds.len() != 2
        || fraction.len() > 3
        || rest.ends_with('.')
        || tag.contains('+')
    {
        return None;
    }
    let minutes = minutes.parse::<u64>().ok()?;
    let seconds = seconds.parse::<u64>().ok()?;
    let millis = match fraction.len() {
        0 => 0,
        n => fraction.parse::<u64>().ok()? * 10u64.pow(3 - n as u32),
    };
    (seconds < 60).then_some((minutes * 60 + seconds) * 1000 + millis)
}
