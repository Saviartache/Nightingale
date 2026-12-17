pub(super) fn trim_metadata(title: &str) -> &str {
    let mut name = title.trim();
    while let Some((before, tag)) = name.rsplit_once(['(', '[', '—', '–', '-']) {
        let tag = tag.trim_end_matches([')', ']']).trim().to_lowercase();
        if before.trim().is_empty() || !metadata(&tag) {
            break;
        }
        name = before.trim_end();
    }
    name
}

pub(super) fn without_feature(name: &str) -> &str {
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
