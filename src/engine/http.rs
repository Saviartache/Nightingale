use super::worker::Interrupt;
use crate::content_blocker::{ContentBlocker, stream_url};
use reqwest::{Client, Response, StatusCode, Url, header};
use std::io::{self, Read, Seek, SeekFrom};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

#[cfg(test)]
#[path = "../../tests/engine/http.rs"]
mod tests;

pub(super) struct HttpReader {
    interrupt: Interrupt,
    client: Client,
    url: Url,
    response: Response,
    validator: Option<header::HeaderValue>,
    length: Option<u64>,
    seekable: bool,
    position: u64,
    pending: Vec<u8>,
    offset: usize,
    failed: Arc<AtomicBool>,
}

impl HttpReader {
    pub fn open(
        mut interrupt: Interrupt,
        client: Client,
        blocker: &ContentBlocker,
        raw: &str,
        failed: Arc<AtomicBool>,
    ) -> Result<Self, String> {
        let url = stream_url(raw)?;
        let provider = if url.query().is_some() {
            "youtube"
        } else {
            "direct"
        };
        if blocker.enabled(provider) {
            if interrupt.wait(blocker.refresh())?.is_err() {
                eprintln!(r#"{{"event":"filter_update_failed"}}"#);
            }
            if blocker.blocked(provider, url.as_str(), url.as_str(), "media") {
                return Err("Поток заблокирован правилами фильтрации".into());
            }
        }
        let request = client
            .get(url.clone())
            .header(header::ACCEPT_ENCODING, "identity");
        let response = interrupt
            .wait(request.send())?
            .map_err(|_| "Не удалось открыть аудиопоток")?;
        if response.url() != &url {
            return Err("Перенаправление потока запрещено".into());
        }
        Self::from_response(interrupt, client, response, failed)
    }

    fn from_response(
        interrupt: Interrupt,
        client: Client,
        response: Response,
        failed: Arc<AtomicBool>,
    ) -> Result<Self, String> {
        if response.status() != StatusCode::OK {
            return Err(format!("Сервер отклонил запрос ({})", response.status()));
        }
        let headers = response.headers();
        let validator = headers
            .get(header::ETAG)
            .filter(|value| !value.as_bytes().starts_with(b"W/"))
            .or_else(|| headers.get(header::LAST_MODIFIED))
            .cloned();
        let length = response.content_length();
        let seekable = length.is_some()
            && headers
                .get(header::ACCEPT_RANGES)
                .is_some_and(|v| v == "bytes");
        Ok(Self {
            interrupt,
            client,
            url: response.url().clone(),
            response,
            validator,
            length,
            seekable,
            position: 0,
            pending: Vec::new(),
            offset: 0,
            failed,
        })
    }

    pub fn seekable_len(&self) -> Option<u64> {
        self.length.filter(|_| self.seekable)
    }

    fn fill(&mut self) -> io::Result<bool> {
        loop {
            let chunk = self
                .interrupt
                .wait(self.response.chunk())
                .map_err(io::Error::other)?
                .map_err(|_| io::Error::other("Ошибка чтения потока"))?;
            let Some(bytes) = chunk else {
                if self.length.is_some_and(|len| self.position != len) {
                    return Err(io::ErrorKind::UnexpectedEof.into());
                }
                return Ok(false);
            };
            if !bytes.is_empty() {
                if self
                    .length
                    .is_some_and(|len| bytes.len() as u64 > len - self.position)
                {
                    return Err(io::ErrorKind::InvalidData.into());
                }
                self.offset = 0;
                self.pending.clear();
                self.pending.extend_from_slice(&bytes);
                return Ok(true);
            }
        }
    }

    fn change_range(&mut self, start: u64, length: u64) -> io::Result<()> {
        let mut request = self
            .client
            .get(self.url.clone())
            .header(header::ACCEPT_ENCODING, "identity")
            .header(header::RANGE, format!("bytes={start}-"));
        if let Some(tag) = &self.validator {
            request = request.header(header::IF_RANGE, tag.clone());
        }
        let response = self
            .interrupt
            .wait(request.send())
            .map_err(io::Error::other)?
            .map_err(|_| io::Error::other("Не удалось перемотать поток"))?;
        let expected = format!("bytes {start}-{}/{length}", length - 1);
        if response.status() != StatusCode::PARTIAL_CONTENT
            || response.url() != &self.url
            || response
                .content_length()
                .is_some_and(|len| len != length - start)
            || response
                .headers()
                .get(header::CONTENT_RANGE)
                .is_none_or(|v| v != &expected)
        {
            return Err(io::ErrorKind::InvalidData.into());
        }
        self.response = response;
        Ok(())
    }
}

impl Read for HttpReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() || self.length == Some(self.position) {
            return Ok(0);
        }
        if self.offset == self.pending.len()
            && !self
                .fill()
                .inspect_err(|_| self.failed.store(true, Ordering::Relaxed))?
        {
            return Ok(0);
        }
        let len = buf.len().min(self.pending.len() - self.offset);
        buf[..len].copy_from_slice(&self.pending[self.offset..self.offset + len]);
        self.offset += len;
        self.position += len as u64;
        Ok(len)
    }
}

impl Seek for HttpReader {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        let next = match from {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::Current(n) => self.position.checked_add_signed(n),
            SeekFrom::End(n) => self.length.and_then(|len| len.checked_add_signed(n)),
        }
        .ok_or(io::ErrorKind::InvalidInput)?;
        if self.position != next {
            let len = self.seekable_len().ok_or(io::ErrorKind::Unsupported)?;
            if next > len {
                return Err(io::ErrorKind::InvalidInput.into());
            }
            if next != len {
                self.change_range(next, len)?;
            }
            self.offset = 0;
            self.pending.clear();
            self.position = next;
        }
        Ok(next)
    }
}
