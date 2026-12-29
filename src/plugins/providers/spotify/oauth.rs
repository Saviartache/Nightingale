#[cfg(feature = "desktop")]
mod saved;

use super::super::pkce::{self, REDIRECT, random};
use super::web;
use reqwest::{Client, Url, header};
use serde::{Deserialize, Serialize};
use std::time::Duration;
use tokio::time::Instant;

#[cfg(test)]
#[path = "../../../../tests/plugins/providers/spotify/oauth.rs"]
mod tests;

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

/// What earlier starts found out about playback on this account.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Marks {
    /// Spotify has given this account a song key.
    pub given: bool,
    /// The user already knows that playback is closed.
    pub told: bool,
}

pub(super) struct Token {
    pub access: String,
    pub marks: Marks,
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
        let mut fresh = renew(client, &self.client_id, &self.refresh).await?;
        fresh.marks = self.marks;
        #[cfg(feature = "desktop")]
        self.replace(fresh).await?;
        #[cfg(not(feature = "desktop"))]
        {
            *self = fresh;
        }
        Ok(self.header()?)
    }

    pub async fn mark(&mut self, marks: Marks) -> Result<(), String> {
        if self.marks == marks {
            return Ok(());
        }
        self.marks = marks;
        #[cfg(feature = "desktop")]
        self.save_again().await?;
        Ok(())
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

fn authorize(id: &str, scopes: &str, state: &str, verifier: &str) -> Result<Url, String> {
    let mut url = Url::parse("https://accounts.spotify.com/authorize").expect("static URL");
    url.query_pairs_mut().append_pair("scope", scopes);
    pkce::authorize(url, id, state, verifier)
}

pub(super) async fn login(
    client: &Client,
    id: &str,
    scopes: &str,
    lang: crate::i18n::Language,
) -> Result<Token, String> {
    let state = random()?;
    let verifier = random()?;
    let url = authorize(id, scopes, &state, &verifier)?;
    let code = pkce::receive(url, &state, lang).await?;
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
    let response = pkce::exchange(client, TOKEN_URL, fields)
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
        marks: Marks::default(),
        client_id: client_id.into(),
        refresh: refresh.into(),
        expires: Instant::now() + Duration::from_secs(ttl - (ttl / 10).min(60)),
        #[cfg(feature = "desktop")]
        saved: saved::State::default(),
    })
}
