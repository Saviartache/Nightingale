use super::state::{Reply, Report};
use base64::prelude::{BASE64_URL_SAFE_NO_PAD, Engine};
use httparse::{EMPTY_HEADER, Header, Request};
use reqwest::Url;
use std::io;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

const HTML: &str = include_str!("../../../../../assets/youtube/player.html");
const SCRIPT: &str = include_str!("../../../../../assets/youtube/player.js");
const HEADERS: &str = concat!(
    "Cache-Control: no-store\r\nConnection: close\r\n",
    "X-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\n",
    "Cross-Origin-Resource-Policy: same-origin\r\n",
    "Referrer-Policy: strict-origin-when-cross-origin\r\n",
    "Content-Security-Policy: default-src 'none'; frame-ancestors 'none'; ",
    "base-uri 'none'; form-action 'none'; connect-src 'self'; img-src data:; ",
    "script-src 'self' https://www.youtube.com https://s.ytimg.com; ",
    "frame-src https://www.youtube.com https://www.youtube-nocookie.com; ",
    "style-src 'unsafe-inline'\r\n"
);
const MAX_BODY: usize = 512;

pub(super) struct Access {
    host: String,
    origin: String,
    key: String,
}

impl Access {
    pub fn new(host: String) -> Result<Self, String> {
        let mut bytes = [0; 32];
        getrandom::fill(&mut bytes).map_err(|_| "Не удалось создать сеанс YouTube")?;
        Ok(Self {
            origin: format!("http://{host}"),
            host,
            key: BASE64_URL_SAFE_NO_PAD.encode(bytes),
        })
    }

    pub fn url(&self) -> Url {
        let mut url = Url::parse(&self.origin).expect("loopback origin");
        url.set_fragment(Some(&self.key));
        url
    }
}

#[derive(Debug, PartialEq)]
pub(super) enum Route {
    Index,
    Script,
    Sync(usize),
    Watch,
}

pub(super) enum Incoming {
    Sync(TcpStream, Report),
    Watch(TcpStream),
}

fn header<'a>(headers: &[Header<'a>], name: &str) -> Option<&'a str> {
    let mut values = headers.iter().filter(|h| h.name.eq_ignore_ascii_case(name));
    let value = std::str::from_utf8(values.next()?.value).ok()?;
    values.next().is_none().then_some(value)
}

pub(super) fn route(access: &Access, bytes: &[u8]) -> Option<Route> {
    let mut slots = [EMPTY_HEADER; 48];
    let mut request = Request::new(&mut slots);
    if request.parse(bytes).ok()?.is_partial() || request.version != Some(1) {
        return None;
    }
    let headers = request.headers;
    if header(headers, "Host")? != access.host
        || headers
            .iter()
            .any(|h| h.name.eq_ignore_ascii_case("Transfer-Encoding"))
    {
        return None;
    }
    match (request.method?, request.path?) {
        ("GET", "/") => Some(Route::Index),
        ("GET", "/player.js") => Some(Route::Script),
        ("POST", path @ ("/sync" | "/watch")) => {
            let size = header(headers, "Content-Length")?.parse().ok()?;
            if !(1..=MAX_BODY).contains(&size)
                || header(headers, "Origin")? != access.origin
                || header(headers, "Content-Type")? != "application/json"
                || header(headers, "X-Nightingale")? != access.key
            {
                return None;
            }
            if path == "/watch" {
                (size == 2).then_some(Route::Watch)
            } else {
                Some(Route::Sync(size))
            }
        }
        _ => None,
    }
}

pub(super) async fn accept(mut socket: TcpStream, access: &Access) -> Option<Incoming> {
    let mut bytes = [0; 8192];
    let mut used = 0;
    let end = loop {
        let count = socket.read(&mut bytes[used..]).await.ok()?;
        if count == 0 {
            return None;
        }
        let start = used.saturating_sub(3);
        used += count;
        if let Some(i) = bytes[start..used].windows(4).position(|w| w == b"\r\n\r\n") {
            break start + i + 4;
        }
    };
    match route(access, &bytes[..end]) {
        Some(Route::Index) => send(&mut socket, "text/html", HTML).await.ok()?,
        Some(Route::Script) => send(&mut socket, "text/javascript", SCRIPT).await.ok()?,
        Some(Route::Watch) if used <= end + 2 && end + 2 <= bytes.len() => {
            socket.read_exact(&mut bytes[used..end + 2]).await.ok()?;
            if &bytes[end..end + 2] == b"{}" {
                return Some(Incoming::Watch(socket));
            }
        }
        Some(Route::Sync(size)) if used <= end + size && end + size <= bytes.len() => {
            socket.read_exact(&mut bytes[used..end + size]).await.ok()?;
            let report: Report = serde_json::from_slice(&bytes[end..end + size]).ok()?;
            if report.valid() {
                return Some(Incoming::Sync(socket, report));
            }
        }
        _ => socket
            .write_all(b"HTTP/1.1 404 Not Found\r\nConnection: close\r\nContent-Length: 0\r\n\r\n")
            .await
            .ok()?,
    }
    None
}

// No content length: the end of the session is signalled by dropping this socket.
pub(super) async fn watch(mut socket: TcpStream) -> io::Result<TcpStream> {
    let response = format!(
        "HTTP/1.1 200 OK\r\n{HEADERS}Content-Type: text/event-stream; charset=utf-8\r\n\r\n: open\n\n"
    );
    socket.write_all(response.as_bytes()).await?;
    Ok(socket)
}

async fn send(socket: &mut TcpStream, mime: &str, body: &str) -> io::Result<()> {
    let head = format!(
        "HTTP/1.1 200 OK\r\n{HEADERS}Content-Type: {mime}; charset=utf-8\r\nContent-Length: {}\r\n\r\n",
        body.len()
    );
    socket.write_all(head.as_bytes()).await?;
    socket.write_all(body.as_bytes()).await
}

pub(super) async fn reply(mut socket: TcpStream, reply: &Reply) -> io::Result<()> {
    let body = serde_json::to_string(reply)?;
    send(&mut socket, "application/json", &body).await
}
