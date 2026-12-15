use super::Site;
use reqwest::{RequestBuilder, Url, header};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::time::Duration;

const LIMIT: usize = 2 * 1024 * 1024;
const LARGE: &str = "Слишком большой ответ Hitmo";
const UNAVAILABLE: &str = "Hitmo недоступен. Проверьте адрес сервиса в настройках";
pub(super) const INVALID: &str = "Hitmo вернул неполные данные каталога";
pub(super) const MISSING: &str = "Запись не найдена на Hitmo";

// Read one JSON value from the component stream. Never execute site JavaScript.
pub(super) fn field<T: DeserializeOwned>(data: &str, key: &str) -> Result<T, String> {
    let (_, value) = data.split_once(key).ok_or(INVALID)?;
    let mut decoder = serde_json::Deserializer::from_str(value);
    T::deserialize(&mut decoder).map_err(|_| INVALID.to_owned())
}

async fn receive(request: RequestBuilder, limit: usize) -> Result<String, String> {
    let mut response = request
        .timeout(Duration::from_secs(12))
        .send()
        .await
        .map_err(|_| UNAVAILABLE)?;
    if !response.status().is_success() {
        return Err(format!("{UNAVAILABLE} · HTTP {}", response.status()));
    }
    let length = response.content_length().unwrap_or_default();
    if length > limit as u64 {
        return Err(LARGE.into());
    }
    let mut data = Vec::with_capacity(length as usize);
    while let Some(chunk) = response.chunk().await.map_err(|_| UNAVAILABLE)? {
        if chunk.len() > limit - data.len() {
            return Err(LARGE.into());
        }
        data.extend_from_slice(&chunk);
    }
    String::from_utf8(data).map_err(|_| INVALID.to_owned())
}

impl Site {
    pub(super) async fn page(&self, mut url: Url) -> Result<Option<String>, String> {
        url.query_pairs_mut().append_key_only("_rsc");
        let request = self
            .client
            .get(url)
            .header("RSC", "1")
            .header(header::ACCEPT, "text/x-component");
        let data = receive(request, LIMIT).await?;
        if data.contains(r#":E{"digest":"NEXT_HTTP_ERROR_FALLBACK;404"}"#) {
            return Ok(None);
        }
        Ok(Some(data))
    }

    // The site publishes build-specific identifiers for its "load more" operations.
    pub(super) async fn action(&self, scripts: &[String], name: &str) -> Result<String, String> {
        for path in scripts {
            let url = self.base.join(path).map_err(|_| INVALID)?;
            let script = receive(self.client.get(url), 512 * 1024).await?;
            if let Some(id) = action_id(&script, name) {
                return Ok(id.to_owned());
            }
        }
        Err("Hitmo не предоставил продолжение списка".into())
    }

    pub(super) async fn next(
        &self,
        url: &Url,
        action: &str,
        params: Value,
    ) -> Result<String, String> {
        let request = self
            .client
            .post(url.clone())
            .header("Next-Action", action)
            .header(header::CONTENT_TYPE, "text/plain;charset=UTF-8")
            .header(header::ACCEPT, "text/x-component")
            .header(header::ORIGIN, self.base.origin().ascii_serialization())
            .body(json!([{"params": params}]).to_string());
        receive(request, LIMIT).await
    }
}

pub(super) fn scripts(data: &str) -> Vec<String> {
    data.split(r#""src":""#)
        .skip(1)
        .filter_map(|rest| rest.split_once('"').map(|pair| pair.0))
        .filter(|path| {
            path.strip_prefix("/_next/static/chunks/")
                .and_then(|file| file.strip_suffix(".js"))
                .is_some_and(|stem| {
                    (1..=128).contains(&stem.len())
                        && stem
                            .bytes()
                            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
                })
        })
        .take(10)
        .map(str::to_owned)
        .collect()
}

fn action_id<'a>(script: &'a str, name: &str) -> Option<&'a str> {
    let suffix = format!(r#","{name}")"#);
    script
        .split(r#"createServerReference)(""#)
        .skip(1)
        .find_map(|rest| {
            let (id, args) = rest.split_once('"')?;
            (id.len() == 42
                && id.bytes().all(|b| b.is_ascii_hexdigit())
                && args.split_once(';')?.0.ends_with(&suffix))
            .then_some(id)
        })
}
