use super::style::MAX_BYTES;
use reqwest::StatusCode as Status;
use std::io;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;

const HEADER_LIMIT: usize = 8192;
const TIMEOUT: Duration = Duration::from_secs(5);
const SECURITY: &str = "Connection: close\r\nCache-Control: no-store\r\n\
    X-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\n\
    Cross-Origin-Resource-Policy: same-origin\r\n\
    Content-Security-Policy: default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; \
    img-src 'self'; connect-src 'self'; frame-src 'self'; frame-ancestors 'self'; \
    base-uri 'none'; form-action 'none'\r\n";

pub(super) enum Request {
    Read(String),
    Write(Vec<u8>),
}

pub(super) async fn receive(socket: &mut TcpStream, host: &str) -> Result<Request, Status> {
    timeout(TIMEOUT, request(socket, host))
        .await
        .map_err(|_| Status::REQUEST_TIMEOUT)?
}

async fn request(socket: &mut TcpStream, host: &str) -> Result<Request, Status> {
    let mut buffer = vec![0; HEADER_LIMIT];
    let mut used = 0usize;
    let end = loop {
        let start = used.saturating_sub(3);
        let read = socket
            .read(&mut buffer[used..])
            .await
            .map_err(|_| Status::BAD_REQUEST)?;
        if read == 0 {
            return Err(Status::BAD_REQUEST);
        }
        used += read;
        if let Some(i) = buffer[start..used]
            .windows(4)
            .position(|s| s == b"\r\n\r\n")
        {
            break start + i + 4;
        }
        if used == HEADER_LIMIT {
            return Err(Status::REQUEST_HEADER_FIELDS_TOO_LARGE);
        }
    };
    let (path, length) = parse(&buffer[..end], host)?;
    if used - end > length {
        return Err(Status::BAD_REQUEST);
    }
    if length == 0 {
        return Ok(Request::Read(path.to_owned()));
    }
    buffer.copy_within(end..used, 0);
    buffer.resize(length, 0);
    socket
        .read_exact(&mut buffer[used - end..])
        .await
        .map_err(|_| Status::BAD_REQUEST)?;
    Ok(Request::Write(buffer))
}

fn parse<'a>(bytes: &'a [u8], host: &str) -> Result<(&'a str, usize), Status> {
    let mut headers = [httparse::EMPTY_HEADER; 48];
    let mut request = httparse::Request::new(&mut headers);
    if request.parse(bytes).ok() != Some(httparse::Status::Complete(bytes.len()))
        || request.version != Some(1)
    {
        return Err(Status::BAD_REQUEST);
    }
    let header = |name| {
        let mut values = request
            .headers
            .iter()
            .filter(|h| h.name.eq_ignore_ascii_case(name));
        let value = values.next().map(|h| h.value);
        if values.next().is_some() {
            return Err(Status::BAD_REQUEST);
        }
        Ok(value)
    };
    let origin = header("origin")?;
    if header("host")? != Some(host.as_bytes())
        || origin.is_some_and(|s| s.strip_prefix(b"http://") != Some(host.as_bytes()))
    {
        return Err(Status::FORBIDDEN);
    }
    if header("transfer-encoding")?.is_some() {
        return Err(Status::BAD_REQUEST);
    }
    let length = match header("content-length")? {
        Some(raw) if raw.iter().all(u8::is_ascii_digit) => std::str::from_utf8(raw)
            .ok()
            .and_then(|s| s.parse::<usize>().ok())
            .ok_or(Status::BAD_REQUEST)?,
        Some(_) => return Err(Status::BAD_REQUEST),
        None => 0,
    };
    let path = request.path.ok_or(Status::BAD_REQUEST)?;
    match (request.method, path) {
        (Some("GET"), _) if length == 0 => Ok((path, 0)),
        (Some("PUT"), "/api/style") => {
            if origin.is_none() {
                return Err(Status::FORBIDDEN);
            }
            if header("content-type")? != Some(b"application/json") {
                return Err(Status::UNSUPPORTED_MEDIA_TYPE);
            }
            match length {
                0 => Err(Status::BAD_REQUEST),
                1..=MAX_BYTES => Ok((path, length)),
                _ => Err(Status::PAYLOAD_TOO_LARGE),
            }
        }
        _ => Err(Status::METHOD_NOT_ALLOWED),
    }
}

pub(super) async fn write(socket: &mut TcpStream, bytes: &[u8]) -> io::Result<()> {
    timeout(TIMEOUT, socket.write_all(bytes)).await?
}

pub(super) async fn reply(
    socket: &mut TcpStream,
    status: Status,
    content_type: &str,
    data: &[u8],
) -> io::Result<()> {
    if status == Status::NO_CONTENT {
        let header = format!("HTTP/1.1 {status}\r\n{SECURITY}\r\n");
        return write(socket, header.as_bytes()).await;
    }
    let length = data.len();
    let header = format!(
        "HTTP/1.1 {status}\r\n{SECURITY}Content-Type: {content_type}\r\nContent-Length: {length}\r\n\r\n"
    );
    write(socket, header.as_bytes()).await?;
    write(socket, data).await
}

pub(super) async fn start_events(socket: &mut TcpStream) -> io::Result<()> {
    let header = format!(
        "HTTP/1.1 200 OK\r\n{SECURITY}Content-Type: text/event-stream; charset=utf-8\r\n\r\n"
    );
    write(socket, header.as_bytes()).await
}
