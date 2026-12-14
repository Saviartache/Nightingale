use super::{AudioSource, bookmark, page, valid_id};
use crate::core::{PlaybackSource, Track};
use crate::network::stream_url;
use reqwest::{Client, Url};
use serde_json::Value;
use std::cmp::Reverse;

#[cfg(test)]
#[path = "../../../../tests/plugins/providers/stream.rs"]
mod tests;

pub(super) struct Media {
    pub track: Track,
    pub audio: Result<Vec<AudioSource>, String>,
}

pub(super) async fn read(client: &Client, id: &str) -> Result<Media, String> {
    player(client, id, media).await
}

pub(super) async fn player<T: Send + 'static>(
    client: &Client,
    id: &str,
    decode: impl FnOnce(&Value, &str) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    if !valid_id(id) {
        return Err("Неверный ID видео".into());
    }
    let mut url = Url::parse("https://www.youtube.com/watch").expect("static URL");
    url.query_pairs_mut().append_pair("v", id);
    let html = page::fetch(client, url).await?;
    let id = id.to_owned();
    tokio::task::spawn_blocking(move || {
        let data = page::extract(&html, "ytInitialPlayerResponse")
            .ok_or("На странице нет публичных данных проигрывателя")?;
        parse(&data, &id, decode)
    })
    .await
    .map_err(|_| "Ошибка чтения данных трека")?
}

fn parse<T>(
    data: &Value,
    id: &str,
    decode: impl FnOnce(&Value, &str) -> Result<T, String>,
) -> Result<T, String> {
    match data["playabilityStatus"]["status"].as_str() {
        Some("OK") => {}
        Some("LOGIN_REQUIRED" | "AGE_CHECK_REQUIRED") => {
            return Err("Запись требует подтверждения на YouTube. В сведениях о треке выберите «В браузере»".into());
        }
        _ => return Err("YouTube не разрешает воспроизведение этой записи".into()),
    }
    let details = &data["videoDetails"];
    if details["videoId"] != id || details["isPrivate"] == true {
        return Err("Нет открытых данных выбранного трека".into());
    }
    decode(data, id)
}

fn media(data: &Value, id: &str) -> Result<Media, String> {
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
    Ok(Media {
        track,
        audio: sources(data),
    })
}

pub(super) fn streaming_data(data: &Value) -> Result<&Value, String> {
    let streams = &data["streamingData"];
    if data["videoDetails"]["isLive"] == true || protected(streams) {
        return Err("Прямые трансляции и защищённые записи не поддерживаются".into());
    }
    Ok(streams)
}

fn sources(data: &Value) -> Result<Vec<AudioSource>, String> {
    let streams = streaming_data(data)?;
    let mut choices: Vec<_> = streams["adaptiveFormats"]
        .as_array()
        .into_iter()
        .flatten()
        .take(256)
        .filter_map(source)
        .collect();
    if choices.is_empty() {
        if streams.get("serverAbrStreamingUrl").is_some() {
            return Err("YouTube предлагает только SABR. Откройте трек через «В браузере» или привяжите свой файл".into());
        }
        return Err("YouTube не предоставил открытый аудиопоток AAC для этой записи".into());
    }
    choices.sort_by_key(|(rate, _)| Reverse(*rate));
    choices.dedup_by_key(|(rate, _)| *rate);
    Ok(choices.into_iter().map(|(_, source)| source).collect())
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

pub(super) fn direct_url(format: &Value) -> Option<Url> {
    if protected(format) {
        return None;
    }
    let url = stream_url(format["url"].as_str()?).ok()?;
    if !url.domain()?.ends_with(".googlevideo.com") || url.path() != "/videoplayback" {
        return None;
    }
    Some(url)
}

fn source(format: &Value) -> Option<(u64, AudioSource)> {
    if format["audioTrack"]["audioIsDefault"] == false {
        return None;
    }
    let mime = format["mimeType"].as_str()?;
    if !mime.starts_with("audio/mp4;") || !mime.contains("mp4a.40.2\"") {
        return None;
    }
    let url = direct_url(format)?;
    let bps = format["averageBitrate"]
        .as_u64()
        .or_else(|| format["bitrate"].as_u64())?;
    if !(8000..=1_000_000).contains(&bps) {
        return None;
    }
    let rate = (bps + 500) / 1000;
    Some((
        rate,
        AudioSource {
            playback: PlaybackSource::Direct("youtube", url.to_string()),
            format: "m4a".into(),
            quality: format!("{rate} кбит/с"),
            download: Some(url.into()),
        },
    ))
}
