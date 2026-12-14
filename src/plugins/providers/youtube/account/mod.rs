mod browser;
mod vault;

use super::page;
use reqwest::Client;
use serde::Deserialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};
use tokio::sync::Mutex;
use vault::{Desktop, Grant};

pub(super) use browser::open;

#[cfg(test)]
#[path = "../../../../../tests/plugins/providers/google_auth.rs"]
mod tests;

const SCOPE: &str = "https://www.googleapis.com/auth/youtube.readonly";
const AUTH_ERROR: &str = "Google не подтвердил доступ к YouTube. Повторите вход";
const BUSY: &str = "Смена аккаунта Google уже выполняется";

#[derive(Default)]
pub(super) struct Account {
    current: RwLock<Option<Arc<Session>>>,
    changing: Mutex<()>,
}

impl Account {
    pub fn session(&self) -> Option<Arc<Session>> {
        self.current.read().ok()?.clone()
    }

    fn replace(&self, new: Option<Session>) -> Result<(), String> {
        let mut current = self.current.write().map_err(|_| AUTH_ERROR)?;
        if let Some(old) = current.take() {
            old.active.store(false, Ordering::Release);
        }
        *current = new.map(Arc::new);
        Ok(())
    }

    pub async fn restore(&self) -> Result<bool, String> {
        let _guard = self.changing.lock().await;
        if self.session().is_some() {
            return Ok(true);
        }
        let Some(grant) = vault::load().await? else {
            return Ok(false);
        };
        self.replace(Some(Session::new(crate::network::client()?, grant, None)))?;
        Ok(true)
    }

    pub async fn login(&self, path: Option<PathBuf>) -> Result<(), String> {
        let _guard = self.changing.try_lock().map_err(|_| BUSY)?;
        let desktop = Desktop::read(path).await?;
        // Token requests always use a non-redirecting client, even in a custom provider registry.
        let client = crate::network::client()?;
        let auth = browser::authorize(&desktop.client_id).await?;
        let fields = [
            ("grant_type", "authorization_code"),
            ("code", auth.code.as_str()),
            ("code_verifier", auth.verifier.as_str()),
            ("redirect_uri", auth.redirect.as_str()),
        ];
        let mut tokens = exchange(&client, &desktop, &fields).await?;
        let grant = Grant {
            desktop,
            refresh_token: tokens.refresh_token.take().ok_or(AUTH_ERROR)?,
        };
        vault::save(&grant).await?;
        self.replace(Some(Session::new(client, grant, Some(tokens.access()))))
    }

    pub async fn logout(&self) -> Result<(), String> {
        let _guard = self.changing.try_lock().map_err(|_| BUSY)?;
        vault::remove().await?;
        self.replace(None)
    }
}

pub(super) struct Session {
    pub client: Client,
    grant: Grant,
    active: AtomicBool,
    access: Mutex<Option<Access>>,
}

struct Access {
    value: Arc<str>,
    expiry: Instant,
}

impl Session {
    fn new(client: Client, grant: Grant, access: Option<Access>) -> Self {
        Self {
            client,
            grant,
            active: AtomicBool::new(true),
            access: Mutex::new(access),
        }
    }

    pub fn check(&self) -> Result<(), String> {
        self.active
            .load(Ordering::Acquire)
            .then_some(())
            .ok_or_else(|| "Выполнен выход из YouTube".into())
    }

    pub async fn token(&self, rejected: Option<&Arc<str>>) -> Result<Arc<str>, String> {
        let mut access = self.access.lock().await;
        self.check()?;
        if let Some(cached) = &*access
            && Instant::now() < cached.expiry
            && rejected.is_none_or(|value| !Arc::ptr_eq(&cached.value, value))
        {
            return Ok(cached.value.clone());
        }
        let fields = [
            ("grant_type", "refresh_token"),
            ("refresh_token", self.grant.refresh_token.as_str()),
        ];
        let tokens = exchange(&self.client, &self.grant.desktop, &fields).await?;
        self.check()?;
        let fresh = tokens.access();
        let token = fresh.value.clone();
        *access = Some(fresh);
        Ok(token)
    }
}

#[derive(Deserialize)]
struct Tokens {
    access_token: String,
    refresh_token: Option<String>,
    token_type: String,
    scope: String,
    expires_in: u64,
}

impl Tokens {
    fn access(self) -> Access {
        Access {
            value: self.access_token.into(),
            expiry: Instant::now() + Duration::from_secs(self.expires_in.saturating_sub(60)),
        }
    }
}

fn valid_token(value: &str) -> bool {
    (1..=4096).contains(&value.len()) && value.bytes().all(|b| b.is_ascii_graphic())
}

fn decode_tokens(bytes: &[u8]) -> Result<Tokens, String> {
    let tokens: Tokens = serde_json::from_slice(bytes).map_err(|_| AUTH_ERROR)?;
    if !tokens.token_type.eq_ignore_ascii_case("Bearer")
        || !valid_token(&tokens.access_token)
        || tokens
            .refresh_token
            .as_deref()
            .is_some_and(|t| !valid_token(t))
        || !tokens.scope.split_ascii_whitespace().any(|s| s == SCOPE)
        || !(1..=86400).contains(&tokens.expires_in)
    {
        return Err(AUTH_ERROR.into());
    }
    Ok(tokens)
}

async fn exchange(
    client: &Client,
    desktop: &Desktop,
    fields: &[(&str, &str)],
) -> Result<Tokens, String> {
    let mut params = fields.to_vec();
    params.push(("client_id", &desktop.client_id));
    if let Some(secret) = &desktop.client_secret {
        params.push(("client_secret", secret));
    }
    let response = client
        .post("https://oauth2.googleapis.com/token")
        .timeout(Duration::from_secs(12))
        .form(&params)
        .send()
        .await
        .map_err(|_| "Нет связи с сервером входа Google")?;
    if !response.status().is_success() {
        return Err(AUTH_ERROR.into());
    }
    decode_tokens(&page::body(response, 16 * 1024).await?)
}
