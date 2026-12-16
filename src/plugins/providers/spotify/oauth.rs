mod callback;
#[cfg(feature = "desktop")]
mod saved;

use super::web;
use base64::prelude::{BASE64_URL_SAFE_NO_PAD, Engine};
use reqwest::{Client, Url, header};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::time::Duration;
use tokio::{net::TcpListener, time::Instant};

#[cfg(test)]
#[path = "../../../../tests/plugins/providers/spotify/oauth.rs"]
mod tests;

const REDIRECT: &str = "http://127.0.0.1:8989/login";
const TOKEN_URL: &str = "https://accounts.spotify.com/api/token";
const INVALID: &str = "Spotify не подтвердил доступ. Войдите заново";
const OFFLINE: &str = "Не удалось подключиться к Spotify";

#[derive(Debug)]
pub(super) enum Error {
    Revoked,
    Request(String),
}

impl From<String> for Error {
    fn from(message: String) -> Self {
        Self::Request(message)
    }
}

impl Error {
    pub fn message(self) -> String {
        match self {
            Self::Revoked => INVALID.into(),
            Self::Request(message) => message,
        }
    }
}

pub(super) struct Token {
    pub access: String,
    client_id: String,
    refresh: String,
    expires: Instant,
    #[cfg(feature = "desktop")]
    saved: saved::State,
}

impl Token {
    pub fn header(&self) -> Result<header::HeaderValue, String> {
        let mut value = header::HeaderValue::from_str(&format!("Bearer {}", self.access))
            .map_err(|_| INVALID)?;
        value.set_sensitive(true);
        Ok(value)
    }

    pub async fn current(
        &mut self,
        client: &Client,
        rejected: Option<&header::HeaderValue>,
    ) -> Result<header::HeaderValue, Error> {
        let header = self.header()?;
        if self.expires > Instant::now() && rejected != Some(&header) {
            return Ok(header);
        }
        let fresh = renew(client, &self.client_id, &self.refresh).await?;
        #[cfg(feature = "desktop")]
        self.replace(fresh).await?;
        #[cfg(not(feature = "desktop"))]
        {
            *self = fresh;
        }
        Ok(self.header()?)
    }
}

async fn renew(client: &Client, id: &str, refresh: &str) -> Result<Token, Error> {
    let fields = [
        ("grant_type", "refresh_token"),
        ("refresh_token", refresh),
        ("client_id", id),
    ];
    let response = exchange(client, &fields).await?;
    Ok(decode(&response, id, Some(refresh))?)
}

fn random() -> Result<String, String> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(|_| "Не удалось запустить вход в Spotify")?;
    Ok(BASE64_URL_SAFE_NO_PAD.encode(bytes))
}

fn authorize(id: &str, scopes: &str, state: &str, verifier: &str) -> Result<Url, String> {
    if id.len() != 32 || !id.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err("Проверьте Client ID приложения Spotify".into());
    }
    let challenge = BASE64_URL_SAFE_NO_PAD.encode(Sha256::digest(verifier));
    let mut url = Url::parse("https://accounts.spotify.com/authorize").expect("static URL");
    url.query_pairs_mut()
        .append_pair("response_type", "code")
        .append_pair("client_id", id)
        .append_pair("scope", scopes)
        .append_pair("redirect_uri", REDIRECT)
        .append_pair("state", state)
        .append_pair("code_challenge_method", "S256")
        .append_pair("code_challenge", &challenge);
    Ok(url)
}

pub(super) async fn login(client: &Client, id: &str, scopes: &str) -> Result<Token, String> {
    let state = random()?;
    let verifier = random()?;
    let url = authorize(id, scopes, &state, &verifier)?;
    let redirect = Url::parse(REDIRECT).expect("fixed loopback callback");
    let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, redirect.port().unwrap()))
        .await
        .map_err(|_| "Порт 8989 для входа в Spotify занят")?;
    web::open(url).await?;
    let code = tokio::time::timeout(
        Duration::from_secs(180),
        callback::receive(listener, &state),
    )
    .await
    .map_err(|_| "Время входа в Spotify истекло")??;
    let fields = [
        ("grant_type", "authorization_code"),
        ("code", code.as_str()),
        ("redirect_uri", REDIRECT),
        ("client_id", id),
        ("code_verifier", verifier.as_str()),
    ];
    let response = exchange(client, &fields).await.map_err(Error::message)?;
    decode(&response, id, None)
}

async fn exchange(client: &Client, fields: &[(&str, &str)]) -> Result<String, Error> {
    let mut form = Url::parse("about:blank").expect("static URL");
    form.query_pairs_mut().extend_pairs(fields);
    let response = client
        .post(TOKEN_URL)
        .timeout(Duration::from_secs(15))
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(form.query().expect("form fields").to_owned())
        .send()
        .await
        .map_err(|_| OFFLINE.to_owned())?;
    if matches!(response.status().as_u16(), 400 | 401) {
        return Err(Error::Revoked);
    }
    Ok(web::body(response, "Spotify", 32 * 1024).await?)
}

#[derive(Deserialize)]
struct Response {
    access_token: String,
    token_type: String,
    refresh_token: Option<String>,
    expires_in: u64,
}

fn decode(raw: &str, client_id: &str, old: Option<&str>) -> Result<Token, String> {
    let value: Response = serde_json::from_str(raw).map_err(|_| INVALID)?;
    let refresh = value.refresh_token.as_deref().or(old).ok_or(INVALID)?;
    let valid = |s: &str| (1..=8192).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_graphic());
    if !value.token_type.eq_ignore_ascii_case("Bearer")
        || !valid(&value.access_token)
        || !valid(refresh)
        || value.expires_in == 0
    {
        return Err(INVALID.into());
    }
    let ttl = value.expires_in.min(3600);
    Ok(Token {
        access: value.access_token,
        client_id: client_id.into(),
        refresh: refresh.into(),
        expires: Instant::now() + Duration::from_secs(ttl - (ttl / 10).min(60)),
        #[cfg(feature = "desktop")]
        saved: saved::State::default(),
    })
}
