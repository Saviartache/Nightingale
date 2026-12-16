use super::{INCOMPLETE, Provider, Track, Url, Value, html, json, stream, web};

pub(super) fn featured(p: &Provider, row: &Value) -> Option<Track> {
    let data = &row["playerData"];
    if data["isStreamingDisabled"] != false {
        return None;
    }
    let id = data["id"].as_u64().filter(|n| *n != 0)?;
    stream(data["streamUrl"].as_str()?, id)?;
    let url = Url::parse(data["url"].as_str()?).ok()?;
    let mut track = p.site.track(p.site.key(&url)?);
    track.title = html::label(data["title"].as_str()?)?;
    track.artist = html::label(data["artistName"].as_str()?)?;
    track.album = data["album"]["title"]
        .as_str()
        .and_then(html::label)
        .unwrap_or_default();
    let duration = data["duration"].as_f64()?;
    if !(0.001..=86400.0).contains(&duration) {
        return None;
    }
    track.duration_ms = (duration * 1000.0) as u64;
    track.format = "mp3".into();
    track.quality = "128 кбит/с".into();
    track.artwork = data["artId"]
        .as_u64()
        .and_then(|id| p.artwork(&format!("https://f4.bcbits.com/img/a{id}_5.jpg")));
    Some(track)
}

pub(super) async fn tracks(p: &Provider, limit: usize) -> Result<Vec<Track>, String> {
    let body = json!({
        "category_id": 0, "cursor": "*", "size": limit, "slice": "top",
        "tag_norm_names": [], "geoname_id": 0, "include_result_types": ["a", "s"],
        "time_facet_id": null,
    });
    let request = p
        .client
        .post("https://bandcamp.com/api/discover/1/discover_web")
        .header("Content-Type", "application/json")
        .body(body.to_string());
    let body = web::fetch(request, "Bandcamp", 1024 * 1024).await?;
    let data: Value = serde_json::from_str(&body).map_err(|_| INCOMPLETE)?;
    let tracks: Vec<_> = data["results"]
        .as_array()
        .ok_or(INCOMPLETE)?
        .iter()
        .filter_map(|row| featured(p, row))
        .take(limit)
        .collect();
    if tracks.is_empty() {
        return Err(INCOMPLETE.into());
    }
    Ok(tracks)
}
