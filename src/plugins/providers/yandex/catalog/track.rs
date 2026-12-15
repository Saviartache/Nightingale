use super::{Track, Value, links};
use reqwest::Url;

pub fn text(value: &Value) -> Option<&str> {
    let s = value.as_str()?.trim();
    (!s.is_empty() && s.len() <= 4096 && !s.chars().any(char::is_control)).then_some(s)
}

fn artwork(item: &Value, album: &Value) -> Option<String> {
    let raw = text(&item["coverUri"]).or_else(|| text(&album["coverUri"]))?;
    let path = raw.strip_prefix("https://").unwrap_or(raw);
    let url = Url::parse(&format!("https://{}", path.replace("%%", "400x400"))).ok()?;
    links::allows_artwork(&url).then(|| url.into())
}

pub fn artists(item: &Value) -> Option<String> {
    let mut names = String::new();
    for artist in item["artists"].as_array().into_iter().flatten() {
        let Some(name) = text(&artist["name"]) else {
            continue;
        };
        if !names.is_empty() {
            names.push_str(", ");
        }
        if names.len() + name.len() > 4096 {
            return None;
        }
        names.push_str(name);
    }
    Some(names)
}

pub fn identifier(value: &Value) -> Option<String> {
    match value {
        Value::String(s) if links::valid_id(s) => Some(s.clone()),
        Value::Number(n) if n.as_u64()? > 0 => Some(n.to_string()),
        _ => None,
    }
}

pub fn parse(item: &Value) -> Option<Track> {
    if item["available"] == false {
        return None;
    }
    let id = identifier(&item["id"])?;
    let title = text(&item["title"])?;
    let title = match text(&item["version"]) {
        Some(version) if title.len() + version.len() + 3 <= 8192 => format!("{title} ({version})"),
        _ => title.to_owned(),
    };
    let album = &item["albums"][0];
    Some(Track {
        id: format!("yandex:{id}"),
        provider: "yandex".into(),
        source_id: id,
        title,
        artist: artists(item)?,
        album: text(&album["title"]).unwrap_or_default().into(),
        duration_ms: item["durationMs"]
            .as_u64()
            .filter(|&n| n <= i64::MAX as u64)
            .unwrap_or_default(),
        artwork: artwork(item, album),
        ..Track::default()
    })
}
