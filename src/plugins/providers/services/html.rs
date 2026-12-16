use super::{Call, Details, INCOMPLETE, Provider, Track, Url};
use serde_json::Value;
use std::ops::Range;

pub(super) async fn pages(
    p: &Provider,
    base: Url,
    field: &str,
    size: usize,
    range: Range<usize>,
    parse: fn(&Provider, &Url, &str) -> Vec<Track>,
) -> Result<Vec<Track>, String> {
    let mut tracks = Vec::with_capacity(range.len());
    for page in range.start / size..range.end.div_ceil(size) {
        let mut url = base.clone();
        if page > 0 {
            url.query_pairs_mut()
                .append_pair(field, &(page + 1).to_string());
        }
        let body = p.get(url).await?;
        let rows = parse(p, &base, &body);
        let last = rows.len() < size;
        let offset = range.start.saturating_sub(page * size);
        let end = (range.end - page * size).min(size);
        tracks.extend(rows.into_iter().take(end).skip(offset));
        if last {
            break;
        }
    }
    Ok(tracks)
}

pub(super) fn decode(raw: &str) -> String {
    let mut result = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some((before, after)) = rest.split_once('&') {
        result.push_str(before);
        rest = after;
        let Some(end) = after.bytes().take(12).position(|b| b == b';') else {
            result.push('&');
            continue;
        };
        let entity = &after[..end];
        let value = match entity {
            "amp" => Some('&'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "nbsp" => Some(' '),
            "ndash" => Some('–'),
            "mdash" => Some('—'),
            _ => entity.strip_prefix('#').and_then(|code| {
                let n = match code.strip_prefix(['x', 'X']) {
                    Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                    None => code.parse().ok()?,
                };
                char::from_u32(n).filter(|c| !c.is_control())
            }),
        };
        if let Some(c) = value {
            result.push(c);
            rest = &after[end + 1..];
        } else {
            result.push('&');
        }
    }
    result.push_str(rest);
    result
}

pub(super) fn label(raw: &str) -> Option<String> {
    let value = raw.trim();
    if value.is_empty() || value.len() > 2048 || value.chars().any(char::is_control) {
        return None;
    }
    Some(decode(value))
}

pub(super) fn attr<'a>(tag: &'a str, key: &str) -> Option<&'a str> {
    let mut input = tag;
    while let Some((name, tail)) = input.trim_start().split_once('=') {
        let raw = tail.trim_start();
        let quote = raw.chars().next()?;
        if !matches!(quote, '"' | '\'') {
            input = raw.split_once(char::is_whitespace)?.1;
            continue;
        }
        let (value, rest) = raw[1..].split_once(quote)?;
        if name.split_whitespace().next_back() == Some(key) {
            return Some(value);
        }
        input = rest;
    }
    None
}

pub(super) fn meta(html: &str, name: &str) -> Option<String> {
    html.split("<meta ").skip(1).find_map(|part| {
        let tag = part.split_once('>')?.0;
        let key = attr(tag, "property").or_else(|| attr(tag, "name"))?;
        (key == name).then_some(())?;
        label(attr(tag, "content")?)
    })
}

pub(super) fn duration(raw: &str) -> Option<u64> {
    let mut rest = raw.strip_prefix("PT")?;
    let mut seconds = 0u64;
    for (unit, multiplier) in [('H', 3600u64), ('M', 60), ('S', 1)] {
        if let Some((value, tail)) = rest.split_once(unit) {
            let amount = value.parse::<u64>().ok()?;
            seconds = seconds.checked_add(amount.checked_mul(multiplier)?)?;
            rest = tail;
        }
    }
    (rest.is_empty() && (1..=86400).contains(&seconds)).then(|| seconds * 1000)
}

pub(super) fn schema(html: &str, kind: &str) -> Option<Value> {
    html.split("<script ").skip(1).find_map(|part| {
        let (tag, body) = part.split_once('>')?;
        if attr(tag, "type") != Some("application/ld+json") {
            return None;
        }
        let record: Value = serde_json::from_str(body.split_once("</script>")?.0).ok()?;
        let ty = &record["@type"];
        (ty == kind || ty.as_array().is_some_and(|a| a.iter().any(|v| v == kind))).then_some(record)
    })
}

pub(super) fn recording(data: &Value, track: &mut Track) -> Option<()> {
    track.title = label(data["name"].as_str()?)?;
    let artist = &data["byArtist"];
    track.artist = match artist.as_array() {
        Some(entries) => entries
            .iter()
            .filter_map(|entry| label(entry["name"].as_str()?))
            .take(10)
            .collect::<Vec<_>>()
            .join(", "),
        None => artist["name"].as_str().and_then(label).unwrap_or_default(),
    };
    track.album = data["inAlbum"]["name"]
        .as_str()
        .and_then(label)
        .unwrap_or_default();
    track.duration_ms = data["duration"]
        .as_str()
        .and_then(duration)
        .unwrap_or_default();
    Some(())
}

pub(super) fn details(p: &Provider, track: Track, url: Url) -> Call<'_, Details> {
    Box::pin(async move {
        let html = p.get(url).await?;
        let track = parse(p, track, &html).ok_or(INCOMPLETE)?;
        Ok(Details { track, audio: None })
    })
}

fn parse(p: &Provider, mut track: Track, html: &str) -> Option<Track> {
    let data = schema(html, "MusicRecording");
    let raw = match data.as_ref().and_then(|item| item.get("url")) {
        Some(value) => value.as_str()?.to_owned(),
        None => meta(html, "og:url")?,
    };
    if p.site.key(&Url::parse(&raw).ok()?)? != track.source_id {
        return None;
    }
    if let Some(data) = data {
        recording(&data, &mut track)?;
        track.artwork = data["image"].as_str().and_then(|s| p.artwork(s));
    } else {
        if !matches!(meta(html, "og:type")?.as_str(), "music.song" | "song") {
            return None;
        }
        track.title = meta(html, "og:title")?;
    }
    if track.duration_ms == 0 {
        track.duration_ms = meta(html, "music:duration")
            .and_then(|s| s.parse::<u64>().ok())
            .filter(|&s| s <= 86400)
            .unwrap_or_default()
            * 1000;
    }
    if track.artwork.is_none() {
        track.artwork = meta(html, "og:image").and_then(|s| p.artwork(&s));
    }
    Some(track)
}

#[cfg(test)]
#[path = "../../../../tests/plugins/providers/services/html.rs"]
mod tests;
