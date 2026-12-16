use crate::core::SegmentError;
use crate::core::engine::retry::retry_after;
use reqwest::{RequestBuilder, Response, StatusCode, header};
use std::time::Duration;

pub(super) fn transport(error: reqwest::Error) -> SegmentError {
    let retry = error.is_connect()
        || error.is_timeout()
        || error.is_request()
        || error.is_body()
        || error.is_decode();
    let message = super::audio_error(error).into();
    if retry {
        SegmentError::Interrupted(message)
    } else {
        SegmentError::Invalid(message)
    }
}

pub(super) async fn send(request: RequestBuilder) -> Result<Response, SegmentError> {
    let response = request.send().await.map_err(transport)?;
    let status = response.status();
    if status.is_success() {
        return Ok(response);
    }
    if status == StatusCode::FORBIDDEN {
        return Err(SegmentError::Forbidden(retry_after(&response)));
    }
    let message = format!("YouTube отклонил запрос аудио · HTTP {}", status.as_u16());
    if matches!(
        status,
        StatusCode::BAD_GATEWAY | StatusCode::SERVICE_UNAVAILABLE | StatusCode::GATEWAY_TIMEOUT
    ) && !response.headers().contains_key(header::RETRY_AFTER)
    {
        Err(SegmentError::Interrupted(message))
    } else {
        Err(SegmentError::Invalid(message))
    }
}

// Each attempt owns its parser and bytes. Only a complete fragment reaches the decoder.
pub(super) async fn retry<T, F: Future<Output = Result<T, SegmentError>>>(
    mut attempt: impl FnMut() -> F,
) -> Result<T, SegmentError> {
    for delay in [200, 600] {
        match attempt().await {
            Err(SegmentError::Interrupted(_)) => {
                tokio::time::sleep(Duration::from_millis(delay)).await
            }
            result => return result,
        }
    }
    attempt().await
}
