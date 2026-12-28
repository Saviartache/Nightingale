use super::{PREFIX, Slot, network};
use crate::core::engine::retry::{Forbidden, retry_after};
use reqwest::{Client, Response, StatusCode, header};

pub(super) async fn get(
    client: &Client,
    slot: &Slot,
    range: Option<(u64, &Meta)>,
) -> reqwest::Result<Response> {
    let mut retry = Forbidden::default();
    loop {
        let mut request = client
            .get(slot.url().clone())
            .header(header::ACCEPT_ENCODING, "identity");
        if let Some((start, meta)) = range {
            request = request.header(header::RANGE, format!("bytes={start}-"));
            if let Some(tag) = &meta.validator {
                request = request.header(header::IF_RANGE, tag.clone());
            }
        }
        let response = network::get(request).await?;
        if response.status() != StatusCode::FORBIDDEN
            || slot.provider() != "youtube"
            || response.url() != slot.url()
        {
            return Ok(response);
        }
        let Some(delay) = retry.delay(retry_after(&response)) else {
            return Ok(response);
        };
        drop(response);
        tokio::time::sleep(delay).await;
    }
}

#[derive(Clone)]
pub(super) struct Meta {
    pub length: Option<u64>,
    pub seekable: bool,
    pub validator: Option<header::HeaderValue>,
    cacheable: bool,
}

impl Meta {
    pub fn read(response: &Response) -> Result<Self, String> {
        if response.status() != StatusCode::OK && !complete_range(response) {
            return Err(format!("Сервер отклонил запрос ({})", response.status()));
        }
        if !identity(response) || response.content_length() == Some(0) {
            return Err("Недопустимое содержимое аудиопотока".into());
        }
        let headers = response.headers();
        let length = response.content_length();
        let seekable = length.is_some()
            && headers
                .get(header::ACCEPT_RANGES)
                .is_some_and(|v| v == "bytes");
        let validator = headers
            .get(header::ETAG)
            .filter(|v| v.to_str().is_ok_and(network::strong_etag))
            .or_else(|| {
                headers.get(header::LAST_MODIFIED).filter(|v| {
                    v.to_str()
                        .is_ok_and(|s| s.len() == 29 && s.ends_with(" GMT"))
                })
            })
            .cloned();
        let cacheable = cacheable(response);
        Ok(Self {
            length,
            seekable,
            validator,
            cacheable,
        })
    }

    pub fn resumable(&self) -> bool {
        self.seekable && self.validator.is_some()
    }

    pub fn recording_len(&self) -> Option<usize> {
        self.length
            .filter(|&len| self.cacheable && (1..=super::MAX_RECORDING as u64).contains(&len))
            .map(|len| len as usize)
    }

    pub fn target(&self) -> Option<usize> {
        let len = self.length?;
        if !self.cacheable || (len > PREFIX as u64 && !self.resumable()) {
            return None;
        }
        Some(len.min(PREFIX as u64) as usize)
    }

    pub fn valid_range(&self, response: &Response, start: u64, length: u64) -> bool {
        let expected = format!("bytes {start}-{}/{length}", length - 1);
        response.status() == StatusCode::PARTIAL_CONTENT
            && identity(response)
            && (!self.cacheable || cacheable(response))
            && response
                .content_length()
                .is_none_or(|len| len == length - start)
            && response
                .headers()
                .get(header::CONTENT_RANGE)
                .is_some_and(|v| v == &expected)
            && self.validator.as_ref().is_none_or(|tag| {
                let name = if tag.as_bytes().starts_with(b"\"") {
                    header::ETAG
                } else {
                    header::LAST_MODIFIED
                };
                response.headers().get(name).is_none_or(|v| v == tag)
            })
    }
}

fn cacheable(response: &Response) -> bool {
    response
        .headers()
        .get_all(header::CACHE_CONTROL)
        .iter()
        .all(|value| {
            value.to_str().is_ok_and(|directives| {
                !directives
                    .split(',')
                    .any(|s| s.trim().eq_ignore_ascii_case("no-store"))
            })
        })
}

// Some media endpoints send 206 even for a request without a Range header.
fn complete_range(response: &Response) -> bool {
    if response.status() != StatusCode::PARTIAL_CONTENT {
        return false;
    }
    let Some(length) = response.content_length().filter(|n| *n != 0) else {
        return false;
    };
    let mut headers = response.headers().get_all(header::CONTENT_RANGE).iter();
    let expected = format!("bytes 0-{}/{length}", length - 1);
    headers.next().is_some_and(|range| range == &expected) && headers.next().is_none()
}

fn identity(response: &Response) -> bool {
    response
        .headers()
        .get_all(header::CONTENT_ENCODING)
        .iter()
        .all(|v| v == "identity")
}
