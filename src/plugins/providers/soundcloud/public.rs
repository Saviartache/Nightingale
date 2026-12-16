use super::{INCOMPLETE, UNAVAILABLE, api, web};
use reqwest::{Client, Url};
use serde::Deserialize;
use serde_json::Value;
use std::time::Duration;

#[cfg(test)]
#[path = "../../../../tests/plugins/providers/soundcloud/public.rs"]
mod tests;

const MAX_VARIANTS: usize = 3;

#[derive(Deserialize)]
pub(super) struct Streams {
    #[serde(default)]
    transcodings: Vec<Value>,
}

pub(super) struct Variant {
    endpoint: Url,
    pub(super) rate: u16,
}

impl Streams {
    pub(super) fn variants(
        &self,
        track: u64,
        duration: u64,
        app: Option<&str>,
        authorization: Option<&str>,
    ) -> Vec<Variant> {
        let Some(app) =
            app.filter(|s| s.len() == 32 && s.bytes().all(|b| b.is_ascii_alphanumeric()))
        else {
            return Vec::new();
        };
        let Some(ticket) = authorization
            .filter(|s| (1..=2048).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_graphic()))
        else {
            return Vec::new();
        };
        if duration == 0 {
            return Vec::new();
        }
        let prefix = format!("https://api-mobi.soundcloud.com/media/soundcloud:tracks:{track}/");
        let mut variants = Vec::with_capacity(MAX_VARIANTS);
        for data in &self.transcodings {
            let Some(rate) = data["preset"].as_str().and_then(aac_rate) else {
                continue;
            };
            let index = variants.partition_point(|v: &Variant| v.rate > rate);
            if index == MAX_VARIANTS || variants.get(index).is_some_and(|v| v.rate == rate) {
                continue;
            }
            let Some(endpoint) = endpoint(data, &prefix, duration) else {
                continue;
            };
            variants.truncate(MAX_VARIANTS - 1);
            variants.insert(index, Variant { endpoint, rate });
        }
        for variant in &mut variants {
            // The public page supplies the playback parameters for this track only.
            variant
                .endpoint
                .query_pairs_mut()
                .append_pair("client_id", app)
                .append_pair("track_authorization", ticket);
        }
        variants
    }
}

fn aac_rate(preset: &str) -> Option<u16> {
    let value = preset.strip_prefix("aac_")?.strip_suffix('k')?;
    if !matches!(value.as_bytes().first(), Some(b'1'..=b'9')) {
        return None;
    }
    value.parse().ok().filter(|n| (8..=512).contains(n))
}

fn endpoint(data: &Value, prefix: &str, duration: u64) -> Option<Url> {
    if data["snipped"] != false
        || data["format"]["protocol"] != "hls"
        || data["format"]["mime_type"] != "audio/mp4; codecs=\"mp4a.40.2\""
        || data["duration"].as_u64()?.abs_diff(duration) > 2500
    {
        return None;
    }
    let raw = data["url"].as_str()?;
    let id = raw.strip_prefix(prefix)?.strip_suffix("/stream/hls")?;
    if !(1..=64).contains(&id.len()) || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    {
        return None;
    }
    Url::parse(raw).ok()
}

impl Variant {
    pub(super) async fn playlist(&self, client: &Client) -> Result<Url, String> {
        #[derive(Deserialize)]
        struct Response {
            url: String,
        }
        let request = client
            .get(self.endpoint.clone())
            .timeout(Duration::from_secs(6));
        let body = web::fetch(request, "SoundCloud", 16 * 1024).await?;
        let response: Response = serde_json::from_str(&body).map_err(|_| INCOMPLETE)?;
        let url = api::playlist(&response.url)?;
        let expected = self.endpoint.path().split('/').nth(3).ok_or(INCOMPLETE)?;
        if url.path().split('/').nth(3) != Some(expected) {
            return Err(UNAVAILABLE.into());
        }
        Ok(url)
    }
}
