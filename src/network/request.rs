use reqwest::{Method, RequestBuilder, Response, StatusCode, header};
use std::time::Duration;

#[cfg(test)]
#[path = "../../tests/network/request.rs"]
mod tests;

const RECONNECT_DELAY: Duration = Duration::from_millis(350);

/// One retry before any response bytes have been handed to a consumer.
pub(crate) async fn get(request: RequestBuilder) -> reqwest::Result<Response> {
    let (client, request) = request.build_split();
    let request = request?;
    let read = matches!(*request.method(), Method::GET | Method::HEAD);
    let retry = request.try_clone();
    let result = client.execute(request).await;
    if transient(&result, read)
        && let Some(request) = retry
    {
        drop(result);
        tokio::time::sleep(RECONNECT_DELAY).await;
        return client.execute(request).await;
    }
    result
}

fn transient(result: &reqwest::Result<Response>, read: bool) -> bool {
    match result {
        Err(error) => error.is_connect() || (read && error.is_timeout()),
        Ok(response) => {
            read && matches!(
                response.status(),
                StatusCode::BAD_GATEWAY
                    | StatusCode::SERVICE_UNAVAILABLE
                    | StatusCode::GATEWAY_TIMEOUT
            ) && !response.headers().contains_key(header::RETRY_AFTER)
        }
    }
}

pub(crate) fn strong_etag(tag: &str) -> bool {
    (2..=512).contains(&tag.len())
        && tag.starts_with('"')
        && tag.ends_with('"')
        && tag.as_bytes()[1..tag.len() - 1]
            .iter()
            .all(|b| matches!(b, b'!' | b'#'..=b'~'))
}
