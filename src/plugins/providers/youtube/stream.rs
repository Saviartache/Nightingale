use super::{AudioSource, bookmark, guest, page, ranges, sabr, valid_id};
use crate::core::{PlaybackSource, SegmentSource, Segments, Track};
use crate::network::stream_url;
use crate::storage::hex;
use reqwest::{Client, Url};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::cmp::Reverse;
use std::time::Duration;

#[cfg(test)]
#[path = "../../../../tests/plugins/providers/stream.rs"]
mod tests;

pub(super) async fn read(client: &Client, id: &str) -> Result<Track, String> {
    let decode = |data: &Value, id: &str, _: &str| Ok(metadata(data, id));
    player(client, id, &page::FOUND_DELAYS, decode).await
}

enum Selection {
    Ready(Vec<AudioSource>),
    Guest {
        visitor: String,
        fallback: Result<Vec<AudioSource>, String>,
    },
}

pub(super) async fn audio(client: &Client, id: &str) -> Result<Vec<AudioSource>, String> {
    select(client, id, &page::FOUND_DELAYS).await
}

/// The player schedules its own attempts, so a throttled page is reported at once.
pub(super) async fn play(client: &Client, id: &str) -> Result<PlaybackSource, String> {
    select(client, id, &[])
        .await?
        .into_iter()
        .next()
        .map(|source| source.playback)
        .ok_or_else(|| "Нет доступных источников".into())
}

async fn select(
    client: &Client,
    id: &str,
    delays: &[Duration],
) -> Result<Vec<AudioSource>, String> {
    let http = client.clone();
    let decode = move |data: &Value, _: &str, html: &str| sources(data, html, http);
    let selection = player(client, id, delays, decode).await?;
    match selection {
        Selection::Ready(tracks) => Ok(tracks),
        Selection::Guest { visitor, fallback } => {
            let reply = guest::player(client, id, &visitor).await;
            guest_audio(reply, id, client, fallback)
        }
    }
}

async fn player<T: Send + 'static>(
    client: &Client,
    id: &str,
    delays: &[Duration],
    decode: impl FnOnce(&Value, &str, &str) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    if !valid_id(id) {
        return Err("Неверный ID видео".into());
    }
    let mut url = Url::parse("https://www.youtube.com/watch").expect("static URL");
    url.query_pairs_mut().append_pair("v", id);
    let html = page::fetch(client, url, delays).await?;
    let id = id.to_owned();
    tokio::task::spawn_blocking(move || {
        let data = page::extract(&html, "ytInitialPlayerResponse")
            .ok_or("На странице нет публичных данных проигрывателя")?;
        validate(&data, &id)?;
        decode(&data, &id, &html)
    })
    .await
    .map_err(|_| "Ошибка чтения данных трека")?
}

fn validate(data: &Value, id: &str) -> Result<(), String> {
    match data["playabilityStatus"]["status"].as_str() {
        Some("OK") => {}
        Some("LOGIN_REQUIRED" | "AGE_CHECK_REQUIRED") => {
            return Err("Запись недоступна без подтверждения на YouTube".into());
        }
        _ => return Err("YouTube не разрешает воспроизведение этой записи".into()),
    }
    let details = &data["videoDetails"];
    if details["videoId"] != id || details["isPrivate"] == true {
        return Err("Нет открытых данных выбранного трека".into());
    }
    Ok(())
}

fn metadata(data: &Value, id: &str) -> Track {
    let details = &data["videoDetails"];
    let mut track = bookmark(id);
    if let Some(title) = details["title"].as_str().filter(|t| !t.trim().is_empty()) {
        track.title = title.chars().take(1024).collect();
    }
    track.artist = details["author"]
        .as_str()
        .unwrap_or("")
        .chars()
        .take(512)
        .collect();
    track.duration_ms = details["lengthSeconds"]
        .as_str()
        .and_then(|s| s.parse::<u64>().ok())
        .and_then(|n| n.checked_mul(1000))
        .unwrap_or_default();
    track.artwork = Some(format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg"));
    track
}

pub(super) fn streaming_data(data: &Value) -> Result<&Value, String> {
    let streams = &data["streamingData"];
    if data["videoDetails"]["isLive"] == true || protected(streams) {
        return Err("Прямые трансляции и защищённые записи не поддерживаются".into());
    }
    Ok(streams)
}

fn sources(data: &Value, html: &str, client: Client) -> Result<Selection, String> {
    let streams = streaming_data(data)?;
    let id = data["videoDetails"]["videoId"]
        .as_str()
        .ok_or("Неверный ID видео")?;
    let tracks = direct(streams, &client, id);
    if !tracks.is_empty() {
        return Ok(Selection::Ready(tracks));
    }
    let fallback = if streams["serverAbrStreamingUrl"].is_string() {
        sabr::source(client, data).map(|audio| vec![audio])
    } else {
        Err("YouTube не предоставил открытый аудиопоток AAC для этой записи".into())
    };
    if streams["adaptiveFormats"]
        .as_array()
        .is_some_and(|formats| formats.iter().take(256).any(aac))
        && let Some(visitor) = guest::visitor(data, html)
    {
        return Ok(Selection::Guest { visitor, fallback });
    }
    fallback.map(Selection::Ready)
}

fn guest_audio(
    reply: Result<Value, guest::Error>,
    id: &str,
    client: &Client,
    fallback: Result<Vec<AudioSource>, String>,
) -> Result<Vec<AudioSource>, String> {
    let data = match reply {
        Ok(data) => data,
        Err(guest::Error::Transport(message)) => return fallback.map_err(|_| message.into()),
        Err(guest::Error::Player(message)) => return Err(message),
    };
    validate(&data, id)?;
    let tracks = direct(streaming_data(&data)?, client, id);
    if tracks.is_empty() {
        return fallback;
    }
    Ok(tracks)
}

fn direct(streams: &Value, client: &Client, id: &str) -> Vec<AudioSource> {
    let choices: Vec<_> = streams["adaptiveFormats"]
        .as_array()
        .into_iter()
        .flatten()
        .take(256)
        .filter_map(|format| source(format, client, id))
        .collect();
    ranked(choices)
}

fn ranked(mut choices: Vec<(u64, AudioSource)>) -> Vec<AudioSource> {
    choices.sort_by_key(|(rate, _)| Reverse(*rate));
    choices.dedup_by_key(|(rate, _)| *rate);
    choices.into_iter().map(|(_, source)| source).collect()
}

fn protected(data: &Value) -> bool {
    [
        "signatureCipher",
        "cipher",
        "drmFamilies",
        "drmTrackType",
        "licenseInfos",
    ]
    .iter()
    .any(|k| data.get(*k).is_some())
}

pub(super) fn cdn(raw: &str) -> Option<Url> {
    let url = stream_url(raw).ok()?;
    if !url.domain()?.ends_with(".googlevideo.com") || url.path() != "/videoplayback" {
        return None;
    }
    Some(url)
}

pub(super) fn aac(format: &Value) -> bool {
    format["audioTrack"]["audioIsDefault"] != false
        && format["isVb"] != true
        && format["isDrc"] != true
        && format["mimeType"]
            .as_str()
            .and_then(|mime| mime.strip_prefix("audio/mp4;"))
            .is_some_and(|codec| codec.trim() == r#"codecs="mp4a.40.2""#)
        && !protected(format)
}

pub(super) fn bitrate(format: &Value) -> Option<u64> {
    let bps = format["averageBitrate"]
        .as_u64()
        .or_else(|| format["bitrate"].as_u64())?;
    if !(8000..=1_000_000).contains(&bps) {
        return None;
    }
    Some((bps + 500) / 1000)
}

fn number(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| value.as_str()?.parse().ok())
}

fn source(format: &Value, client: &Client, id: &str) -> Option<(u64, AudioSource)> {
    if !aac(format) {
        return None;
    }
    let url = cdn(format["url"].as_str()?)?;
    let rate = bitrate(format)?;
    let download = url.to_string();
    let playback = if let Some(size) = format.get("contentLength") {
        let size = number(size).filter(|n| (1..=crate::storage::MAX_BYTES).contains(n))?;
        let duration =
            number(&format["approxDurationMs"]).filter(|n| *n > 0 && *n <= i64::MAX as u64);
        let recording = Recording::new(id, format, b"ranges");
        ranges::playback(client, url, size, duration, recording)
    } else {
        PlaybackSource::Direct("youtube", url.into())
    };
    Some((
        rate,
        AudioSource {
            playback,
            format: "m4a".into(),
            quality: format!("{rate} кбит/с"),
            download: Some(download),
        },
    ))
}

pub(super) struct Recording {
    pub video: String,
    pub version: String,
}

impl Recording {
    pub fn new(video: &str, format: &Value, delivery: &[u8]) -> Option<Self> {
        if !valid_id(video) {
            return None;
        }
        let itag = number(&format["itag"]).filter(|n| *n > 0)?;
        let modified = number(&format["lastModified"]).filter(|n| *n > 0)?;
        let track = match format["audioTrack"].get("id") {
            Some(id) => id.as_str().filter(|s| (1..=256).contains(&s.len()))?,
            None => "",
        };
        // Signed URLs change independently of the encoded audio.
        let digest = Sha256::new()
            .chain_update(delivery)
            .chain_update(video)
            .chain_update(itag.to_be_bytes())
            .chain_update(modified.to_be_bytes())
            .chain_update(track)
            .finalize();
        Some(Self {
            video: video.to_owned(),
            version: hex(&digest),
        })
    }

    pub async fn refresh(
        &self,
        client: &Client,
        source: &dyn SegmentSource,
    ) -> Result<Segments, String> {
        matching(source, audio(client, &self.video).await?)
    }
}

fn matching(source: &dyn SegmentSource, tracks: Vec<AudioSource>) -> Result<Segments, String> {
    for track in tracks {
        if let PlaybackSource::Segments(stream) = track.playback
            && stream.matches_recording(source)
        {
            return Ok(stream);
        }
    }
    Err("YouTube не предоставил ту же версию аудиодорожки".into())
}
