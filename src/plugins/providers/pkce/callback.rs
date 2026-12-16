use futures::{StreamExt, stream::FuturesUnordered};
use reqwest::Url;
use std::{net::Ipv4Addr, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    time::timeout,
};

#[cfg(test)]
#[path = "../../../../tests/plugins/providers/pkce/callback.rs"]
mod tests;

const FAILED: &str = "Сервис не подтвердил вход";
const CANCELLED: &str = "Вход отменён";
const MAX_BYTES: usize = 8192;
const MAX_CONNECTIONS: usize = 4;
type Outcome = Result<String, &'static str>;

pub(super) async fn receive(listener: TcpListener, state: &str) -> Result<String, String> {
    let address = listener.local_addr().map_err(|_| FAILED)?;
    if address.ip() != Ipv4Addr::LOCALHOST || state.is_empty() {
        return Err(FAILED.into());
    }
    let host = address.to_string();
    // Browsers may open speculative connections before sending the real request.
    let mut connections = FuturesUnordered::new();
    loop {
        tokio::select! {
            Some(result) = connections.next(), if !connections.is_empty() => {
                let result: Option<Outcome> = result;
                if let Some(result) = result {
                    return result.map_err(String::from);
                }
            }
            accepted = listener.accept(), if connections.len() < MAX_CONNECTIONS => {
                let (socket, peer) = accepted.map_err(|_| FAILED)?;
                if peer.ip() == Ipv4Addr::LOCALHOST {
                    connections.push(handle(socket, &host, state));
                }
            }
        }
    }
}

async fn handle(mut socket: TcpStream, host: &str, state: &str) -> Option<Outcome> {
    let result = timeout(Duration::from_secs(3), read(&mut socket, host, state))
        .await
        .ok()?;
    let (status, body) = match &result {
        Some(Ok(_)) => ("200 OK", "Ответ получен. Вернитесь в Nightingale."),
        Some(Err(_)) => ("200 OK", "Вход не выполнен. Вернитесь в Nightingale."),
        None => ("400 Bad Request", "Некорректный запрос."),
    };
    let response = format!(
        "HTTP/1.1 {status}\r\nConnection: close\r\nCache-Control: no-store\r\n\
         Referrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\n\
         Content-Security-Policy: default-src 'none'; frame-ancestors 'none'\r\n\
         Content-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    // Closing a browser tab must not discard an already validated code.
    let _ = timeout(
        Duration::from_secs(1),
        socket.write_all(response.as_bytes()),
    )
    .await;
    result
}

async fn read(socket: &mut TcpStream, host: &str, state: &str) -> Option<Outcome> {
    let mut buffer = [0; MAX_BYTES];
    let mut length: usize = 0;
    while length < buffer.len() {
        let start = length.saturating_sub(3);
        let added = socket.read(&mut buffer[length..]).await.ok()?;
        if added == 0 {
            return None;
        }
        length += added;
        if buffer[start..length].windows(4).any(|s| s == b"\r\n\r\n") {
            return parse(&buffer[..length], host, state);
        }
    }
    None
}

fn parse(bytes: &[u8], host: &str, state: &str) -> Option<Outcome> {
    let mut headers = [httparse::EMPTY_HEADER; 64];
    let mut request = httparse::Request::new(&mut headers);
    if !bytes.starts_with(b"GET /login?")
        || request.parse(bytes).ok()? != httparse::Status::Complete(bytes.len())
        || request.version != Some(1)
    {
        return None;
    }
    let mut found = false;
    for header in request.headers {
        if header.name.eq_ignore_ascii_case("host") {
            if found || header.value != host.as_bytes() {
                return None;
            }
            found = true;
        } else if header.name.eq_ignore_ascii_case("transfer-encoding")
            || header.name.eq_ignore_ascii_case("content-length")
        {
            return None;
        }
    }
    if !found {
        return None;
    }
    params(request.path?.strip_prefix("/login?")?, state)
}

fn params(query: &str, state: &str) -> Option<Outcome> {
    if query.contains('#') || !(2..=3).contains(&query.split('&').count()) {
        return None;
    }
    let mut url = Url::parse("about:blank").ok()?;
    url.set_query(Some(query));
    let mut matched = false;
    let mut description = false;
    let mut outcome = None;
    for (name, value) in url.query_pairs() {
        match name.as_ref() {
            "state" if !matched && value == state => matched = true,
            "code" if outcome.is_none() && valid_code(&value) => {
                outcome = Some(Ok(value.into_owned()))
            }
            "error" if outcome.is_none() && !value.is_empty() => {
                outcome = Some(Err(if value == "access_denied" {
                    CANCELLED
                } else {
                    FAILED
                }));
            }
            "error_description" if !description => description = true,
            _ => return None,
        }
    }
    if !matched || description && !matches!(outcome, Some(Err(_))) {
        return None;
    }
    outcome
}

fn valid_code(code: &str) -> bool {
    (1..=4096).contains(&code.len())
        && code.bytes().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-' | b'.' | b'~' | b'+' | b'/' | b'=')
        })
}
