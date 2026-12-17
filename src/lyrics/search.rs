use super::matching::{Target, clean_title};
use super::{INVALID, Song};
use crate::artists;
use reqwest::Url;
use serde_json::Value;

pub(super) struct Query<'a> {
    pub(super) title: &'a str,
    pub(super) artist: &'a str,
}

fn metadata(text: &str) -> bool {
    if text.len() > 512 || text.chars().any(char::is_control) {
        return false;
    }
    let lower = text.trim().to_ascii_lowercase();
    !lower.contains('\\')
        && !lower.contains("//")
        && !lower.contains(":/")
        && !lower.contains("../")
        && !lower.contains("%2f")
        && !lower.starts_with(['/', '~'])
        && !lower.starts_with("bearer ")
        && !lower.split_whitespace().any(|word| {
            word.split_once('=')
                .is_some_and(|(key, value)| !key.is_empty() && !value.is_empty())
        })
}

impl<'a> Query<'a> {
    pub(super) fn new(title: &'a str, artist: &'a str) -> Option<Self> {
        if !metadata(title) || !metadata(artist) {
            return None;
        }
        let title = clean_title(title);
        let artist = artists::clean(artist);
        title
            .contains(char::is_alphanumeric)
            .then_some(Self { title, artist })
    }

    pub(super) fn url(&self, base: &str) -> Option<Url> {
        let query = format!("{} {}", self.artist, self.title);
        Url::parse_with_params(base, [("q", query.trim())]).ok()
    }

    pub(super) fn searches(&self) -> impl Iterator<Item = Url> {
        let lead = artists::names(self.artist)
            .next()
            .filter(|&name| name != self.artist);
        std::iter::once(self.artist)
            .chain(lead)
            .filter_map(move |artist| {
                Self {
                    title: self.title,
                    artist,
                }
                .url("https://genius.com/api/search/song")
            })
    }

    pub(super) fn best(&self, data: &str) -> Result<Option<Song>, String> {
        let root: Value = serde_json::from_str(data).map_err(|_| INVALID)?;
        let hits = root["response"]["sections"][0]["hits"]
            .as_array()
            .ok_or(INVALID)?;
        let target = Target::new(self.title, self.artist);
        let mut best = None;
        let mut rank = (0, 0);
        let mut ambiguous = false;
        for result in hits.iter().take(20).map(|hit| &hit["result"]) {
            let Some(song) = candidate(result) else {
                continue;
            };
            let Some(score) = target.rank(&song.title, &song.artist) else {
                continue;
            };
            if score > rank {
                rank = score;
                best = Some(song);
                ambiguous = false;
            } else if score == rank && self.artist.is_empty() {
                ambiguous = true;
            }
        }
        Ok(if ambiguous { None } else { best })
    }
}

fn candidate(result: &Value) -> Option<Song> {
    if result["instrumental"] == true
        || matches!(
            result["lyrics_state"].as_str(),
            Some("unreleased" | "instrumental" | "missing")
        )
    {
        return None;
    }
    let url = crate::network::public_url(result["url"].as_str()?).ok()?;
    let slug = url.path().strip_prefix('/')?.strip_suffix("-lyrics")?;
    if url.domain() != Some("genius.com") || slug.is_empty() || slug.contains('/') {
        return None;
    }
    let text = |value: &Value| {
        let s = value.as_str()?.trim();
        (!s.is_empty() && metadata(s)).then(|| s.to_owned())
    };
    Some(Song {
        title: text(&result["title"])?,
        artist: text(&result["primary_artist"]["name"])?,
        url: url.into(),
        lyrics: Default::default(),
    })
}
