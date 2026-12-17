use crate::artists;

pub(super) fn clean_title(title: &str) -> &str {
    let mut name = title.trim();
    while let Some((before, tag)) = name.rsplit_once(['(', '[', '—', '–', '-']) {
        let tag = tag.trim_end_matches([')', ']']).trim().to_lowercase();
        if before.trim().is_empty() || !metadata(&tag) {
            break;
        }
        name = before.trim_end();
    }
    let lower = name.to_ascii_lowercase();
    for sep in [" feat. ", " ft. ", " feat ", " featuring "] {
        if let Some((base, _)) = lower.split_once(sep) {
            return name[..base.len()].trim_end();
        }
    }
    name
}

fn metadata(tag: &str) -> bool {
    matches!(
        tag,
        "audio" | "video" | "lyrics" | "lyric video" | "music video" | "клип" | "текст песни"
    ) || [
        "official ",
        "официальн",
        "feat.",
        "ft.",
        "feat ",
        "featuring ",
        "prod.",
    ]
    .iter()
    .any(|prefix| tag.starts_with(prefix))
        || tag.contains("remaster")
        || tag.contains("ремастер")
}

pub(super) fn key(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .map(|c| if c == 'ё' { 'е' } else { c })
        .collect()
}

// Russian catalog entries on Genius often include a second name in Latin script.
fn bilingual(wanted: &str, name: &str) -> bool {
    let Some((base, alias)) = name.strip_suffix(')').and_then(|s| s.rsplit_once('(')) else {
        return false;
    };
    let cyrillic = |s: &str| s.contains(|c| ('А'..='я').contains(&c) || matches!(c, 'ё' | 'Ё'));
    if cyrillic(base) == cyrillic(alias) {
        return false;
    }
    let alias = key(alias);
    ![
        "mix",
        "live",
        "acoustic",
        "version",
        "edit",
        "demo",
        "translation",
        "cover",
        "instrumental",
        "slowed",
        "spedup",
        "перевод",
        "ремикс",
        "версия",
    ]
    .iter()
    .any(|tag| alias.contains(tag))
        && (wanted == key(base) || wanted == alias)
}

fn one_typo(a: &str, b: &str) -> bool {
    if a.chars().count() < 7 || !a.chars().chain(b.chars()).all(char::is_alphabetic) {
        return false;
    }
    let mut a = a.chars();
    let mut b = b.chars();
    while let (Some(left), Some(right)) = (a.next(), b.next()) {
        if left != right {
            return a.as_str() == b.as_str()
                || a.as_str().strip_prefix(right) == Some(b.as_str())
                || b.as_str().strip_prefix(left) == Some(a.as_str());
        }
    }
    a.as_str().is_empty() && b.as_str().is_empty()
}

pub(super) struct Target {
    title: String,
    artist: String,
    primary: String,
}

impl Target {
    pub(super) fn new(title: &str, artist: &str) -> Self {
        Self {
            title: key(title),
            artist: key(artist),
            primary: key(artists::names(artist).next().unwrap_or_default()),
        }
    }

    pub(super) fn rank(&self, title: &str, artist: &str) -> Option<(u8, u8)> {
        let artist = self.artist_rank(artist)?;
        let title = clean_title(title);
        let candidate = key(title);
        let rank = if self.title == candidate {
            3
        } else if bilingual(&self.title, title) {
            2
        } else if artist == 3 && one_typo(&self.title, &candidate) {
            1
        } else {
            return None;
        };
        Some((rank, artist))
    }

    fn artist_rank(&self, artist: &str) -> Option<u8> {
        let candidate = key(artist);
        if candidate.starts_with("genius") && candidate != "genius" {
            return None;
        }
        if self.artist.is_empty() {
            return Some(0);
        }
        if self.artist == candidate {
            return Some(3);
        }
        if self.primary == candidate || bilingual(&self.artist, artist) {
            return Some(2);
        }
        let lead = artists::names(artist).next()?;
        (self.primary == key(lead) || bilingual(&self.primary, lead)).then_some(1)
    }
}
