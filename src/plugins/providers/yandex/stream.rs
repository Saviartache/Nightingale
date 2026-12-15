use super::{Api, AudioSource, web};
use crate::core::PlaybackSource;
use crate::plugins::providers::registry::parse_url;
use md5::{Digest, Md5};
use reqwest::Url;
use serde_json::Value;
use std::time::Duration;

#[cfg(test)]
#[path = "../../../../tests/plugins/providers/yandex/stream.rs"]
mod tests;

const INVALID: &str = "Яндекс Музыка вернула неверный адрес аудио";
const UNAVAILABLE: &str = "Яндекс Музыка не предоставила доступный MP3 для этой записи";

pub(super) async fn sources(api: &Api, id: &str) -> Result<Vec<AudioSource>, String> {
    let resolve = async {
        let info = api.get(&format!("/tracks/{id}/download-info"), &[]).await?;
        let variant = choose(&info)?;
        // The CDN receives only the short-lived manifest URL, never the account header.
        let request = api.client.get(variant.url.clone());
        let raw = web::fetch(request, "Яндекс Музыка", 16 * 1024).await?;
        let data = serde_json::from_str(&raw).map_err(|_| INVALID)?;
        Ok(vec![variant.source(media_url(&data)?)])
    };
    tokio::time::timeout(Duration::from_secs(20), resolve)
        .await
        .map_err(|_| "Истекло время ожидания аудио Яндекс Музыки")?
}

struct Variant {
    url: Url,
    bitrate: u64,
    preview: bool,
}

impl Variant {
    fn parse(item: &Value) -> Option<Self> {
        if item["codec"] != "mp3" || item["direct"] != false {
            return None;
        }
        let bitrate = item["bitrateInKbps"].as_u64()?;
        let mut url = parse_url(item["downloadInfoUrl"].as_str()?)?;
        if !(1..=512).contains(&bitrate)
            || url.domain() != Some("storage.mds.yandex.net")
            || !url.path().starts_with("/file-download-info/")
            || url.fragment().is_some()
            || url.query_pairs().any(|(key, _)| key == "format")
        {
            return None;
        }
        url.query_pairs_mut().append_pair("format", "json");
        Some(Self {
            url,
            bitrate,
            preview: item["preview"].as_bool()?,
        })
    }

    fn source(self, url: String) -> AudioSource {
        let (playback, suffix) = if self.preview {
            (PlaybackSource::Preview("yandex", url), " · фрагмент")
        } else {
            (PlaybackSource::Direct("yandex", url), "")
        };
        AudioSource {
            playback,
            format: "mp3".into(),
            quality: format!("{} кбит/с{suffix}", self.bitrate),
            download: None,
        }
    }
}

fn choose(info: &Value) -> Result<Variant, String> {
    info.as_array()
        .filter(|list| list.len() <= 64)
        .ok_or(UNAVAILABLE)?
        .iter()
        .filter_map(Variant::parse)
        .max_by_key(|v| (!v.preview, v.bitrate))
        .ok_or_else(|| UNAVAILABLE.to_owned())
}

fn media_url(data: &Value) -> Result<String, String> {
    let path = data["path"].as_str().ok_or(INVALID)?;
    let timestamp = data["ts"].as_str().ok_or(INVALID)?;
    let salt = data["s"].as_str().ok_or(INVALID)?;
    if data["host"] != "mds.storage.yandex.net"
        || !path.starts_with("/rmusic/")
        || path.len() > 4096
        || !path[1..].split('/').all(valid_segment)
        || ![timestamp, salt]
            .iter()
            .all(|v| (1..=256).contains(&v.len()) && v.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return Err(INVALID.into());
    }
    // Public MP3 URL salt and checksum format used by MarshalX/yandex-music-api.
    let checksum = Md5::new()
        .chain_update(b"XGRlBW9FXlekgbPrRHuSiA")
        .chain_update(&path.as_bytes()[1..])
        .chain_update(salt)
        .finalize();
    let digest = crate::storage::hex(&checksum);
    Ok(format!(
        "https://mds.storage.yandex.net/get-mp3/{digest}/{timestamp}{path}"
    ))
}

fn valid_segment(s: &str) -> bool {
    !s.is_empty()
        && !matches!(s, "." | "..")
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b'='))
}
