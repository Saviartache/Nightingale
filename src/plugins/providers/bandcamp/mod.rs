use super::{
    Call, Catalog, CatalogItem, CatalogKind, CatalogPage, Details, INCOMPLETE, MusicProvider,
    Playback, Provider, Site, Track, Url, html, links, web,
};
use serde_json::{Value, json};

mod discover;

#[cfg(test)]
#[path = "../../../../tests/plugins/providers/services/bandcamp.rs"]
mod tests;

pub(super) const SITE: Site = Site {
    artwork: &["f4.bcbits.com", "f1.bcbits.com", "f2.bcbits.com"],
    icon: '\u{f2d5}',
    playback: Playback::Full,
    load,
    list: Some(list),
    search: true,
    chart: true,
    catalog: Some(&Catalog {
        artists: false,
        albums: true,
        parse: album_link,
        search: albums,
        browse: album,
    }),
    ..Site::new(
        "bandcamp",
        "Bandcamp",
        "bandcamp.com",
        parse,
        [28, 153, 177],
    )
};

pub(super) fn artist(host: &str) -> Option<&str> {
    let name = host.strip_suffix(".bandcamp.com")?;
    (!matches!(name, "www" | "api" | "daily" | "support")
        && (1..=63).contains(&name.len())
        && !name.starts_with('-')
        && !name.ends_with('-')
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
    .then_some(name)
}

fn parse(url: &Url) -> Option<String> {
    let name = artist(url.domain()?)?;
    let song = links::path(url).strip_prefix("track/")?;
    links::slug(song).then(|| format!("{name}/track/{song}"))
}

fn album_link(url: &Url) -> Option<(CatalogKind, String)> {
    let artist = artist(url.domain()?)?;
    let album = links::path(url).strip_prefix("album/")?;
    links::slug(album).then(|| (CatalogKind::Album, format!("{artist}/album/{album}")))
}

fn page(body: &str) -> Result<Value, String> {
    let (_, rest) = body.split_once("data-tralbum=\"").ok_or(INCOMPLETE)?;
    let raw = rest.split_once('"').ok_or(INCOMPLETE)?.0;
    serde_json::from_str(&html::decode(raw)).map_err(|_| INCOMPLETE.into())
}

fn cover(p: &Provider, data: &Value) -> Option<String> {
    let art = data["art_id"].as_u64()?;
    p.artwork(&format!("https://f4.bcbits.com/img/a{art}_5.jpg"))
}

fn details(p: &Provider, track: Track, url: &Url, data: &Value) -> Option<Details> {
    let current = &data["current"];
    let id = current["id"].as_u64()?;
    if current["type"] != "track" || id == 0 {
        return None;
    }
    let row = data["trackinfo"]
        .as_array()?
        .iter()
        .find(|row| row["track_id"] == id && row["title_link"] == url.path())?;
    song(p, track, data, row)
}

fn song(p: &Provider, mut track: Track, data: &Value, row: &Value) -> Option<Details> {
    let id = row["track_id"].as_u64().filter(|n| *n > 0)?;
    track.artist = html::label(data["artist"].as_str()?)?;
    track.title = html::label(row["title"].as_str()?)?;
    track.artwork = cover(p, data);
    track.duration_ms = (row["duration"].as_f64()?.clamp(0.0, 86400.0) * 1000.0) as u64;
    track.format = "mp3".into();
    track.quality = "128 кбит/с".into();
    let audio = stream(row["file"]["mp3-128"].as_str()?, id);
    Some(Details { track, audio })
}

fn stream(raw: &str, id: u64) -> Option<Url> {
    let url = crate::network::stream_url(raw).ok()?;
    (url.domain() == Some("t4.bcbits.com")
        && url.query().is_some()
        && url.path().starts_with("/stream/")
        && url.path().ends_with(&format!("/mp3-128/{id}")))
    .then_some(url)
}

fn load(p: &Provider, track: Track, url: Url) -> Call<'_, Details> {
    Box::pin(async move {
        let data = page(&p.get(url.clone()).await?)?;
        details(p, track, &url, &data).ok_or_else(|| INCOMPLETE.into())
    })
}

fn hit(p: &Provider, row: &Value) -> Option<Track> {
    if row["type"] != "t" {
        return None;
    }
    let url = Url::parse(row["item_url_path"].as_str()?).ok()?;
    let mut track = p.site.track(p.site.key(&url)?);
    track.title = html::label(row["name"].as_str()?)?;
    track.artist = html::label(row["band_name"].as_str()?)?;
    track.album = row["album_name"]
        .as_str()
        .and_then(html::label)
        .unwrap_or_default();
    track.artwork = cover(p, row);
    Some(track)
}

fn list(p: &Provider, query: Option<String>, offset: usize, limit: usize) -> Call<'_, Vec<Track>> {
    Box::pin(async move {
        let Some(query) = query else {
            return discover::tracks(p, limit).await;
        };
        p.results
            .window(&query, offset..offset + limit, async {
                let hits = search(p, &query, "t").await?;
                Ok(hits.iter().filter_map(|row| hit(p, row)).collect())
            })
            .await
    })
}

async fn search(p: &Provider, query: &str, kind: &str) -> Result<Vec<Value>, String> {
    let body = json!({"search_text":query, "search_filter":kind, "full_page":true});
    let request = p
        .client
        .post("https://bandcamp.com/api/bcsearch_public_api/1/autocomplete_elastic")
        .header("Content-Type", "application/json")
        .body(body.to_string());
    let text = web::fetch(request, "Bandcamp", 1024 * 1024).await?;
    let mut result: Value = serde_json::from_str(&text).map_err(|_| INCOMPLETE)?;
    match result.get_mut("auto").and_then(|v| v.get_mut("results")) {
        Some(Value::Array(hits)) => Ok(std::mem::take(hits)),
        _ => Err(INCOMPLETE.into()),
    }
}

fn albums(
    p: &Provider,
    _: CatalogKind,
    query: String,
    offset: usize,
    limit: usize,
) -> Call<'_, Vec<CatalogItem>> {
    Box::pin(async move {
        let hits = search(p, &query, "a").await?;
        Ok(hits
            .iter()
            .filter_map(|row| {
                let url = Url::parse(row["item_url_path"].as_str()?).ok()?;
                let mut album = p.catalog_link(&url)?;
                album.title = html::label(row["name"].as_str()?)?;
                album.subtitle = html::label(row["band_name"].as_str()?)?;
                Some(album)
            })
            .skip(offset)
            .take(limit)
            .collect())
    })
}

fn album(p: &Provider, item: CatalogItem, url: Url) -> Call<'_, CatalogPage> {
    Box::pin(async move {
        let data = page(&p.get(url.clone()).await?)?;
        let canonical =
            Url::parse(data["url"].as_str().ok_or(INCOMPLETE)?).map_err(|_| INCOMPLETE)?;
        if data["current"]["type"] != "album"
            || !p
                .catalog_link(&canonical)
                .is_some_and(|entry| entry.id == item.id)
        {
            return Err(INCOMPLETE.into());
        }
        let title =
            html::label(data["current"]["title"].as_str().ok_or(INCOMPLETE)?).ok_or(INCOMPLETE)?;
        let subtitle = html::label(data["artist"].as_str().ok_or(INCOMPLETE)?).ok_or(INCOMPLETE)?;
        let rows = data["trackinfo"]
            .as_array()
            .filter(|r| r.len() <= 1000)
            .ok_or(INCOMPLETE)?;
        let mut tracks = Vec::with_capacity(rows.len());
        for row in rows {
            if !row["file"]["mp3-128"].is_string() {
                continue;
            }
            let path = row["title_link"].as_str().ok_or(INCOMPLETE)?;
            let target = url.join(path).map_err(|_| INCOMPLETE)?;
            if target.domain() != url.domain() || target.path() != path {
                return Err(INCOMPLETE.into());
            }
            let track = p.site.track(p.site.key(&target).ok_or(INCOMPLETE)?);
            let details = song(p, track, &data, row).ok_or(INCOMPLETE)?;
            if details.audio.is_none() {
                continue;
            }
            let mut song = details.track;
            song.album.clone_from(&title);
            tracks.push(song);
        }
        if tracks.is_empty() {
            return Err(super::UNAVAILABLE.into());
        }
        Ok(CatalogPage {
            title,
            subtitle,
            tracks,
            items: Vec::new(),
        })
    })
}
