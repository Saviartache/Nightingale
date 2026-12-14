use reqwest::{RequestBuilder, Response};
use std::time::Duration;

/// Retry one transient connection failure, never an HTTP rejection or a partial body.
pub(crate) async fn get(request: RequestBuilder) -> reqwest::Result<Response> {
    let retry = request.try_clone();
    let result = request.send().await;
    if let Err(error) = &result
        && (error.is_timeout() || error.is_connect())
        && let Some(request) = retry
    {
        tokio::time::sleep(Duration::from_millis(350)).await;
        return request.send().await;
    }
    result
}

pub(crate) fn strong_etag(tag: &str) -> bool {
    (2..=512).contains(&tag.len())
        && tag.starts_with('"')
        && tag.ends_with('"')
        && tag.as_bytes()[1..tag.len() - 1]
            .iter()
            .all(|b| matches!(b, b'!' | b'#'..=b'~'))
}
