use crate::network::gzip;
use reqwest::{Client, RequestBuilder, Response, StatusCode, Url, header};
use serde_json::{Deserializer, Value};
use std::time::Duration;

#[cfg(test)]
#[path = "../../../../tests/plugins/providers/youtube/page.rs"]
mod compression_tests;

const MAX_BYTES: usize = 8 * 1024 * 1024;
const TOO_LARGE: &str = "Превышен допустимый размер ответа YouTube";
// Allow two 8-second connection attempts and the retry delay within one page attempt.
const PAGE_TIMEOUT: Duration = Duration::from_secs(18);
// YouTube answers throttled page requests with a temporary 302 Found.
const FOUND_DELAYS: [Duration; 3] = [
    Duration::from_secs(1),
    Duration::from_secs(5),
    Duration::from_secs(10),
];

fn page_error(error: reqwest::Error) -> &'static str {
    if error.is_timeout() {
        super::TIMEOUT
    } else if error.is_connect() {
        "Не удалось подключиться к YouTube"
    } else if error.is_body() || error.is_decode() {
        "Не удалось прочитать ответ YouTube"
    } else {
        "Не удалось получить страницу YouTube"
    }
}

pub(super) async fn fetch(client: &Client, url: Url) -> Result<String, String> {
    if url.scheme() != "https"
        || !url
            .host_str()
            .is_some_and(|host| super::HOSTS.contains(&host))
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
    {
        return Err("Недопустимый адрес YouTube".into());
    }
    receive(client.get(url), &FOUND_DELAYS).await
}

enum Reply {
    Page(String),
    Found,
}

async fn receive(request: RequestBuilder, delays: &[Duration]) -> Result<String, String> {
    let request = request
        .header(header::ACCEPT, "text/html")
        .header(header::ACCEPT_ENCODING, "gzip");
    for &delay in delays {
        let attempt = request
            .try_clone()
            .ok_or("Не удалось получить страницу YouTube")?;
        match bounded(attempt).await? {
            Reply::Page(html) => return Ok(html),
            Reply::Found => tokio::time::sleep(delay).await,
        }
    }
    match bounded(request).await? {
        Reply::Page(html) => Ok(html),
        Reply::Found => Err(unavailable(StatusCode::FOUND)),
    }
}

async fn bounded(request: RequestBuilder) -> Result<Reply, String> {
    tokio::time::timeout(PAGE_TIMEOUT, attempt(request))
        .await
        .map_err(|_| super::TIMEOUT)?
}

fn unavailable(status: StatusCode) -> String {
    format!("Страница YouTube недоступна · HTTP {status}")
}

async fn attempt(request: RequestBuilder) -> Result<Reply, String> {
    let response = crate::network::get(request).await.map_err(page_error)?;
    if consent(&response) {
        return Err("YouTube требует согласия. Страница недоступна без него".into());
    }
    if response.status() == StatusCode::FOUND {
        return Ok(Reply::Found);
    }
    if !response.status().is_success() {
        return Err(unavailable(response.status()));
    }
    let data = document(response, MAX_BYTES).await?;
    String::from_utf8(data)
        .map(Reply::Page)
        .map_err(|_| "Страница YouTube имеет неверную кодировку".into())
}

fn consent(response: &Response) -> bool {
    response.status().is_redirection()
        && response
            .headers()
            .get(header::LOCATION)
            .and_then(|location| location.to_str().ok())
            .is_some_and(|url| url.starts_with("https://consent.youtube.com/"))
}

pub(super) async fn document(response: Response, limit: usize) -> Result<Vec<u8>, String> {
    let compressed = gzip::encoded(response.headers())?;
    let bytes = body(response, limit).await?;
    if !compressed {
        return Ok(bytes);
    }
    tokio::task::spawn_blocking(move || gzip::decode(bytes, limit))
        .await
        .map_err(|_| "Ошибка распаковки ответа YouTube")?
        .map_err(String::from)
}

pub(super) async fn body(mut response: Response, limit: usize) -> Result<Vec<u8>, String> {
    let expected = response.content_length().unwrap_or_default();
    if expected > limit as u64 {
        return Err(TOO_LARGE.into());
    }
    let mut data = Vec::with_capacity(expected as usize);
    while let Some(bytes) = response.chunk().await.map_err(page_error)? {
        if bytes.len() > limit - data.len() {
            return Err(TOO_LARGE.into());
        }
        data.extend_from_slice(&bytes);
    }
    Ok(data)
}

pub(super) fn version(data: &Value) -> Option<&str> {
    data["responseContext"]["serviceTrackingParams"]
        .as_array()?
        .iter()
        .filter_map(|s| s["params"].as_array())
        .flatten()
        .find(|f| f["key"] == "cver")?["value"]
        .as_str()
        .filter(|s| (1..=128).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_graphic()))
}

pub(super) fn extract(html: &str, marker: &str) -> Option<Value> {
    if marker.is_empty() || html.len() > MAX_BYTES {
        return None;
    }
    let assignments = html.match_indices(marker).filter_map(|(start, _)| {
        if html[..start].ends_with(|c: char| c.is_alphanumeric() || matches!(c, '_' | '$')) {
            return None;
        }
        let suffix = html[start + marker.len()..].trim_start();
        let json = if marker.trim_end().ends_with('=') {
            suffix
        } else {
            suffix
                .strip_prefix("\"]")
                .or_else(|| suffix.strip_prefix("']"))
                .unwrap_or(suffix)
                .trim_start()
                .strip_prefix('=')?
                .trim_start()
        };
        json.starts_with('{').then_some(json)
    });
    // Deserialize a single JSON value, without interpreting the surrounding script.
    assignments.take(4).find_map(|json| {
        Deserializer::from_str(json)
            .into_iter::<Value>()
            .next()?
            .ok()
    })
}

pub(super) async fn initial<T: Send + 'static>(
    client: &Client,
    url: Url,
    parse: impl FnOnce(&Value) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let html = fetch(client, url).await?;
    tokio::task::spawn_blocking(move || {
        let data = extract(&html, "ytInitialData")
            .ok_or("YouTube не предоставил данные каталога на открытой странице")?;
        parse(&data)
    })
    .await
    .map_err(|_| "Сбой разбора каталога YouTube")?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_only_json_values_with_nested_brackets_and_strings() {
        let html = r#"<script>var ytInitialData = {"a":["};", {"b":1}]}; other();</script>"#;
        assert_eq!(extract(html, "ytInitialData").unwrap()["a"][1]["b"], 1);
        assert_eq!(extract(html, "ytInitialData = ").unwrap()["a"][0], "};");
        let window = r#"window["ytInitialPlayerResponse"]={"id":"abc"};"#;
        assert_eq!(
            extract(window, "ytInitialPlayerResponse").unwrap()["id"],
            "abc"
        );
        assert!(extract("invalidytInitialData = {};", "ytInitialData").is_none());
        assert!(extract("ytInitialData = fn({});", "ytInitialData").is_none());
        assert!(extract("ytInitialData = {bad}", "ytInitialData").is_none());
    }

    #[tokio::test]
    async fn rejects_external_and_credentialed_pages_before_requesting() {
        for invalid in [
            "https://www.youtube.com.invalid/",
            "http://www.youtube.com/",
            "https://name@www.youtube.com/",
            "https://www.youtube.com:8443/",
        ] {
            let url = Url::parse(invalid).unwrap();
            assert!(fetch(&Client::new(), url).await.is_err());
        }
    }
}
