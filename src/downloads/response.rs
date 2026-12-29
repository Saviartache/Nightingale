use reqwest::header::{ACCEPT_ENCODING, CONTENT_ENCODING, CONTENT_RANGE, ETAG, IF_RANGE, RANGE};
use reqwest::{Client, Response, StatusCode};
use tokio::time::{Duration, timeout};

use super::{Failure, Job};
use crate::core::{Chunk, Segments};
use crate::network;

pub(super) const MAX_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const INVALID: &str = "Сервер вернул некорректный диапазон аудиофайла";
const SIZE: &str = "Файл пуст или больше 2 ГиБ";
const READ: &str = "Ошибка чтения аудиопотока";

pub(super) struct Source {
    body: Body,
    pub offset: u64,
    pub total: Option<u64>,
    pub etag: Option<String>,
}

enum Body {
    Http(Response),
    Segments(Segments),
}

enum Block<T> {
    Http(T),
    Segment(Chunk, usize),
}

impl<T: AsRef<[u8]>> AsRef<[u8]> for Block<T> {
    fn as_ref(&self) -> &[u8] {
        match self {
            Self::Http(bytes) => bytes.as_ref(),
            Self::Segment(chunk, start) => &chunk.data[*start..],
        }
    }
}

impl Source {
    pub(super) fn segments(segments: Segments) -> Result<Self, String> {
        let size = segments.0.size();
        if !(1..=MAX_BYTES).contains(&size) {
            return Err(SIZE.into());
        }
        // A newly resolved stream has no strong validator for a saved prefix.
        Ok(Self {
            body: Body::Segments(segments),
            offset: 0,
            total: Some(size),
            etag: None,
        })
    }

    pub(super) async fn chunk(
        &mut self,
        position: u64,
    ) -> Result<Option<impl AsRef<[u8]> + use<>>, String> {
        match &mut self.body {
            Body::Http(response) => Ok(response.chunk().await.map_err(|_| READ)?.map(Block::Http)),
            Body::Segments(segments) => {
                let total = self.total.ok_or(INVALID)?;
                if position == total {
                    return Ok(None);
                }
                let chunk = timeout(Duration::from_secs(30), segments.read(position))
                    .await
                    .map_err(|_| "Истекло время ожидания аудиоданных")??;
                let start = chunk.index(position, total).ok_or(INVALID)?;
                Ok(Some(Block::Segment(chunk, start)))
            }
        }
    }
}

pub(super) async fn open(
    client: &Client,
    job: &Job,
    size: u64,
    url: &str,
) -> Result<Source, Failure> {
    let request = || client.get(url).header(ACCEPT_ENCODING, "identity");
    let previous = job.etag.as_ref().filter(|_| size > 0 && size <= MAX_BYTES);
    let initial = if let Some(tag) = previous {
        request()
            .header(RANGE, format!("bytes={size}-"))
            .header(IF_RANGE, tag)
    } else {
        request()
    };
    let mut response = network::get(initial).await.map_err(network_error)?;
    if previous.is_some() && response.status() == StatusCode::RANGE_NOT_SATISFIABLE {
        response = network::get(request()).await.map_err(network_error)?;
    }
    if response.headers().contains_key(CONTENT_ENCODING) {
        return Err("Неожиданное кодирование файла".into());
    }
    let tag = header(&response, ETAG)
        .filter(|s| network::strong_etag(s))
        .filter(|s| job.spec.url.is_some() || !s.contains(['?', '/', ':']))
        .map(str::to_owned);
    let length = response.content_length();
    let (offset, total) = match response.status() {
        StatusCode::OK => (0, length),
        StatusCode::PARTIAL_CONTENT if previous.is_some() && tag.as_ref() == previous => {
            let range = header(&response, CONTENT_RANGE).ok_or(INVALID)?;
            (size, Some(range_total(range, size, length).ok_or(INVALID)?))
        }
        _ => return Err(Failure::status(&response, job.spec.url.is_none())),
    };
    if total.is_some_and(|n| n == 0 || n > MAX_BYTES) {
        return Err(SIZE.into());
    }
    Ok(Source {
        body: Body::Http(response),
        offset,
        total,
        etag: tag,
    })
}

fn header(response: &Response, name: reqwest::header::HeaderName) -> Option<&str> {
    response.headers().get(name)?.to_str().ok()
}

fn network_error(error: reqwest::Error) -> Failure {
    Failure::transient(error.without_url().to_string())
}

fn range_total(value: &str, offset: u64, length: Option<u64>) -> Option<u64> {
    let (range, total) = value.strip_prefix("bytes ")?.split_once('/')?;
    let (start, end) = range.split_once('-')?;
    let total = total.parse::<u64>().ok()?;
    let start = start.parse::<u64>().ok()?;
    let end = end.parse::<u64>().ok()?;
    (start == offset
        && start <= end
        && end.checked_add(1)? == total
        && length.is_none_or(|n| n == total - start))
    .then_some(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_range_must_continue_exactly_where_the_file_ends() {
        assert_eq!(range_total("bytes 8-11/12", 8, Some(4)), Some(12));
        assert_eq!(range_total("bytes 8-11/12", 8, None), Some(12));
        assert_eq!(range_total("bytes 8-11/12", 8, Some(3)), None);
        for invalid in [
            "bytes 7-11/12",
            "bytes 9-11/12",
            "bytes 8-7/8",
            "bytes 8-11/13",
            "bytes 8-11/*",
            "bytes 8-18446744073709551615/0",
        ] {
            assert_eq!(range_total(invalid, 8, None), None);
        }
    }
}
