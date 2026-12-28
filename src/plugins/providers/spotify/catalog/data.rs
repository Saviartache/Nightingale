use super::{CatalogItem, CatalogKind, Track, Url, Value, artwork, links, release};

fn text(value: &Value) -> Option<&str> {
    let raw = value.as_str()?.trim();
    (!raw.is_empty() && raw.len() <= 4096 && !raw.chars().any(char::is_control)).then_some(raw)
}

fn identifier<'a>(item: &'a Value, kind: &str) -> Option<&'a str> {
    let id = item["id"].as_str()?;
    (item["type"] == kind && links::valid_id(id)).then_some(id)
}

fn artists(item: &Value) -> Option<String> {
    let mut result = String::new();
    for person in item["artists"].as_array()? {
        let name = text(&person["name"])?;
        if !result.is_empty() {
            result.push_str(", ");
        }
        if result.len() + name.len() > 4096 {
            return None;
        }
        result.push_str(name);
    }
    (!result.is_empty()).then_some(result)
}

pub(super) fn artist(row: &Value) -> Option<CatalogItem> {
    Some(CatalogItem {
        kind: CatalogKind::Artist,
        id: identifier(row, "artist")?.into(),
        title: text(&row["name"])?.into(),
        subtitle: text(&row["genres"][0]).unwrap_or_default().into(),
        year: None,
    })
}

pub(super) fn album(row: &Value) -> Option<CatalogItem> {
    let mut subtitle = artists(row)?;
    let year = text(&row["release_date"])
        .and_then(release::date)
        .map(|(year, ..)| year);
    if let Some(year) = year {
        subtitle.push_str(" · ");
        subtitle.push_str(&year.to_string());
    }
    Some(CatalogItem {
        kind: CatalogKind::Album,
        id: identifier(row, "album")?.into(),
        title: text(&row["name"])?.into(),
        subtitle,
        year,
    })
}

fn cover(album: &Value) -> Option<String> {
    album["images"].as_array()?.iter().find_map(|image| {
        let raw = text(&image["url"])?;
        let url = Url::parse(raw).ok()?;
        artwork(&url).then(|| url.into())
    })
}

pub(super) fn available(row: &Value) -> bool {
    matches!(row.get("is_local"), None | Some(Value::Bool(false)))
        && matches!(row.get("is_playable"), None | Some(Value::Bool(true)))
        && row["restrictions"]["reason"].is_null()
}

pub(super) fn track(row: &Value) -> Option<Track> {
    album_track(row, &row["album"])
}

pub(super) fn album_track(row: &Value, album: &Value) -> Option<Track> {
    let id = identifier(row, "track")?;
    identifier(album, "album")?;
    if !available(row)
        || !available(album)
        || (!row["album"].is_null() && row["album"]["id"] != album["id"])
    {
        return None;
    }
    Some(Track {
        id: format!("spotify:track:{id}"),
        source_id: format!("track:{id}"),
        provider: "spotify".into(),
        title: text(&row["name"])?.into(),
        artist: artists(row)?,
        album: text(&album["name"])?.into(),
        duration_ms: row["duration_ms"]
            .as_u64()
            .filter(|n| (1..=i64::MAX as u64).contains(n))?,
        artwork: cover(album),
        ..Default::default()
    })
}
