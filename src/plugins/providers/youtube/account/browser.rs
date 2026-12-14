use super::SCOPE;
use base64::prelude::{BASE64_STANDARD, BASE64_URL_SAFE_NO_PAD as BASE64, Engine};
use reqwest::Url;
use sha2::{Digest, Sha256};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::time::timeout;

const LOCAL_ERROR: &str = "Не удалось открыть локальный адрес для входа Google";

pub(super) struct Authorization {
    pub code: String,
    pub verifier: String,
    pub redirect: String,
}

fn random() -> Result<String, String> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(|_| "Не удалось подготовить безопасный вход")?;
    Ok(BASE64.encode(bytes))
}

pub(super) fn challenge(verifier: &str) -> String {
    BASE64.encode(Sha256::digest(verifier.as_bytes()))
}

pub(super) fn consent_url(id: &str, redirect: &str, state: &str, proof: &str) -> Url {
    let mut url = Url::parse("https://accounts.google.com/o/oauth2/v2/auth").expect("static URL");
    url.query_pairs_mut().extend_pairs([
        ("client_id", id),
        ("response_type", "code"),
        ("redirect_uri", redirect),
        ("scope", SCOPE),
        ("state", state),
        ("code_challenge", proof),
        ("code_challenge_method", "S256"),
        ("access_type", "offline"),
        ("prompt", "consent select_account"),
    ]);
    url
}

pub(in super::super) async fn open(url: Url) -> Result<(), String> {
    tokio::task::spawn_blocking(move || open::that_detached(url.as_str()))
        .await
        .map_err(|_| "Сбой запуска браузера")?
        .map_err(|_| "Не удалось открыть системный браузер".into())
}

pub(super) async fn authorize(
    id: &str,
    launch: impl AsyncFnOnce(Url) -> Result<(), String>,
) -> Result<Authorization, String> {
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .await
        .map_err(|_| LOCAL_ERROR)?;
    let host = listener.local_addr().map_err(|_| LOCAL_ERROR)?.to_string();
    let redirect = format!("http://{host}");
    let state = random()?;
    let verifier = random()?;
    launch(consent_url(id, &redirect, &state, &challenge(&verifier))).await?;
    let code = timeout(Duration::from_secs(180), receive(listener, &host, &state))
        .await
        .map_err(|_| "Время входа в Google истекло. Повторите вход")??;
    Ok(Authorization {
        code,
        verifier,
        redirect,
    })
}

async fn receive(listener: TcpListener, host: &str, state: &str) -> Result<String, String> {
    for _ in 0..32 {
        let (socket, _) = listener.accept().await.map_err(|_| LOCAL_ERROR)?;
        if let Ok(Some(outcome)) = timeout(Duration::from_secs(3), read(socket, host, state)).await
        {
            return outcome;
        }
    }
    Err("Google не вернул подтверждение входа".into())
}

pub(super) async fn read(
    mut socket: impl AsyncRead + AsyncWrite + Unpin,
    host: &str,
    state: &str,
) -> Option<Result<String, String>> {
    let mut data = [0; 8192];
    let mut used = 0;
    while !data[..used].ends_with(b"\r\n\r\n") {
        let bytes = socket.read(&mut data[used..]).await.ok()?;
        if bytes == 0 {
            return None;
        }
        used += bytes;
    }
    let outcome = callback(std::str::from_utf8(&data[..used]).ok()?, host, state)?;
    let response = landing(outcome.is_ok());
    if socket.write_all(response.as_bytes()).await.is_err() {
        eprintln!(r#"{{"event":"oauth_browser_disconnected"}}"#);
    }
    Some(outcome)
}

fn landing(approved: bool) -> String {
    const CLEAN: &str = "history.replaceState(null,'','/')";
    let digest = BASE64_STANDARD.encode(Sha256::digest(CLEAN));
    let title = if approved {
        "Вернитесь в Nightingale"
    } else {
        "Вход в Google отменён"
    };
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\n\
         Cache-Control: no-store\r\nReferrer-Policy: no-referrer\r\n\
         X-Content-Type-Options: nosniff\r\nConnection: close\r\n\
         Content-Security-Policy: default-src 'none'; script-src 'sha256-{digest}'; \
         style-src 'unsafe-inline'; frame-ancestors 'none'; base-uri 'none'\r\n\r\n\
         <!doctype html><html lang=ru><meta charset=utf-8><title>Nightingale</title>\
         <script>{CLEAN}</script><style>html{{color-scheme:light dark;font:1rem system-ui}}\
         body{{margin:0;display:grid;place-items:center;min-height:100vh;text-align:center}}\
         h1{{font-size:1.6rem}}p{{opacity:.75}}</style><main><h1>{title}</h1>\
         <p>Эту вкладку можно закрыть.</p></main></html>"
    )
}

pub(super) fn callback(request: &str, host: &str, state: &str) -> Option<Result<String, String>> {
    let mut lines = request.split("\r\n");
    let path = lines
        .next()?
        .strip_prefix("GET /?")?
        .strip_suffix(" HTTP/1.1")?;
    let mut hosts = lines.filter_map(|line| {
        let (key, value) = line.split_once(':')?;
        key.eq_ignore_ascii_case("host").then_some(value.trim())
    });
    if hosts.next()? != host || hosts.next().is_some() || path.contains(['#', ' ']) {
        return None;
    }
    let url = Url::parse(&format!("http://{host}/?{path}")).ok()?;
    let mut valid = false;
    let mut result = None;
    for (key, value) in url.query_pairs() {
        match key.as_ref() {
            "state" if !valid && value == state => valid = true,
            "code" if result.is_none() && super::valid_token(&value) => {
                result = Some(Ok(value.into_owned()));
            }
            "error" if result.is_none() => result = Some(Err("Вход в Google отменён".into())),
            "code" | "state" | "error" => return None,
            _ => {}
        }
    }
    valid.then_some(result).flatten()
}
