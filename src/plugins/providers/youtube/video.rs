use super::{stream, track_id};
use crate::core::Track;
use reqwest::{Client, Url};
use serde_json::Value;

#[cfg(test)]
#[path = "../../../../tests/plugins/providers/video.rs"]
mod tests;

pub(crate) const MAX_BYTES: u64 = 512 * 1024 * 1024;

pub(crate) async fn source(client: &Client, track: &Track) -> Result<Url, String> {
    stream::player(client, track_id(track)?, |data, _, _| select(data)).await
}

fn select(data: &Value) -> Result<Url, String> {
    let streams = stream::streaming_data(data)?;
    for key in ["adaptiveFormats", "formats"] {
        let Some(formats) = streams[key].as_array() else {
            continue;
        };
        let best = formats
            .iter()
            .take(256)
            .filter_map(candidate)
            .max_by_key(|(pixels, bitrate, _)| (*pixels, *bitrate));
        if let Some((_, _, url)) = best {
            return Ok(url);
        }
    }
    Err("Для этой записи YouTube не предоставил прямой видеопоток MP4 (H.264) до 720p".into())
}

fn candidate(format: &Value) -> Option<(u64, u64, Url)> {
    let mime = format["mimeType"].as_str()?;
    let codecs = mime
        .strip_prefix("video/mp4;")?
        .trim()
        .strip_prefix("codecs=\"")?
        .strip_suffix('"')?;
    let profile = codecs.split(',').next()?.strip_prefix("avc1.")?;
    if profile.len() != 6 || !profile.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    if let Some(size) = format.get("contentLength") {
        let bytes = size.as_u64().or_else(|| size.as_str()?.parse().ok())?;
        if !(1..=MAX_BYTES).contains(&bytes) {
            return None;
        }
    }
    let width = format["width"].as_u64()?;
    let height = format["height"].as_u64()?;
    let fps = format["fps"].as_u64()?;
    let bitrate = format["bitrate"]
        .as_u64()
        .or_else(|| format["averageBitrate"].as_u64())?;
    if !(1..=720).contains(&width.min(height))
        || width.max(height) > 1280
        || !(1..=60).contains(&fps)
        || !(1..=12_000_000).contains(&bitrate)
    {
        return None;
    }
    Some((width * height, bitrate, stream::direct_url(format)?))
}
