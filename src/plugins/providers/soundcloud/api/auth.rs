use super::{OFFLINE, web};
use reqwest::header::{ACCEPT, CONTENT_TYPE, HeaderValue};
use reqwest::{Client, RequestBuilder, Url};
use serde::Deserialize;
use std::time::Duration;
use tokio::{sync::Mutex, time::Instant};

#[cfg(test)]
#[path = "../../../../../tests/plugins/providers/soundcloud/api/auth.rs"]
mod tests;

const TOKEN: &str = "https://secure.soundcloud.com/oauth/token";
const INVALID: &str = "SoundCloud не подтвердил доступ приложения";

pub(super) enum Access {
    Fixed(HeaderValue),
    Application(Application),
}

pub(super) struct Application {
    id: String,
    secret: String,
    cache: Mutex<Cache>,
}

#[derive(Default)]
struct Cache {
    session: Option<Session>,
    retry_at: Option<Instant>,
}

struct Session {
    header: HeaderValue,
    expires: Instant,
    refresh: Option<String>,
}

impl Session {
    fn valid(&self, rejected: Option<&HeaderValue>) -> bool {
        self.expires > Instant::now() && rejected != Some(&self.header)
    }
}

fn valid(value: &str) -> bool {
    (1..=4096).contains(&value.len()) && value.bytes().all(|b| b.is_ascii_graphic())
}

fn authorization(token: &str) -> Option<HeaderValue> {
    if !valid(token) {
        return None;
    }
    let mut header = HeaderValue::from_str(&format!("OAuth {token}")).ok()?;
    header.set_sensitive(true);
    Some(header)
}

impl Access {
    pub(super) fn new(
        token: Option<String>,
        id: Option<String>,
        secret: Option<String>,
    ) -> Option<Self> {
        if let Some(token) = token {
            return authorization(&token).map(Self::Fixed);
        }
        let id = id.filter(|s| valid(s) && !s.contains(':'))?;
        Some(Self::Application(Application {
            id,
            secret: secret.filter(|s| valid(s))?,
            cache: Mutex::default(),
        }))
    }

    pub(super) async fn header(
        &self,
        client: &Client,
        rejected: Option<&HeaderValue>,
    ) -> Result<HeaderValue, String> {
        match self {
            Self::Fixed(header) if rejected.is_none() => Ok(header.clone()),
            Self::Fixed(_) => Err("Обновите токен доступа SoundCloud".into()),
            Self::Application(app) => app.authorize(client, rejected).await,
        }
    }
}

impl Application {
    async fn authorize(
        &self,
        client: &Client,
        rejected: Option<&HeaderValue>,
    ) -> Result<HeaderValue, String> {
        // A refresh token is single-use. Serialize exchanges, never stream requests.
        let mut cache = self.cache.lock().await;
        if let Some(session) = &cache.session
            && session.valid(rejected)
        {
            return Ok(session.header.clone());
        }
        if cache.retry_at.is_some_and(|at| at > Instant::now()) {
            return Err("Повторите подключение к SoundCloud через минуту".into());
        }
        cache.retry_at = Some(Instant::now() + Duration::from_secs(60));
        let refresh = cache.session.take().and_then(|session| session.refresh);
        let request = self.request(client, refresh.as_deref());
        let response = request.send().await.map_err(|_| OFFLINE)?;
        let body = web::body(response, "SoundCloud OAuth", 16 * 1024).await?;
        let session = decode(&body)?;
        let header = session.header.clone();
        cache.retry_at = None;
        cache.session = Some(session);
        Ok(header)
    }

    fn request(&self, client: &Client, refresh: Option<&str>) -> RequestBuilder {
        let post = client
            .post(TOKEN)
            .timeout(Duration::from_secs(8))
            .header(ACCEPT, "application/json")
            .header(CONTENT_TYPE, "application/x-www-form-urlencoded");
        let Some(refresh) = refresh else {
            return post
                .basic_auth(&self.id, Some(&self.secret))
                .body("grant_type=client_credentials");
        };
        // Use the URL form encoder for the POST body only.
        let mut form = Url::parse("about:blank").expect("static URL");
        form.query_pairs_mut()
            .append_pair("grant_type", "refresh_token")
            .append_pair("client_id", &self.id)
            .append_pair("client_secret", &self.secret)
            .append_pair("refresh_token", refresh);
        post.body(form.query().expect("form fields").to_owned())
    }
}

#[derive(Deserialize)]
struct Token {
    access_token: String,
    expires_in: u64,
    refresh_token: Option<String>,
}

fn decode(body: &str) -> Result<Session, String> {
    let token: Token = serde_json::from_str(body).map_err(|_| INVALID)?;
    if token.expires_in == 0 || token.refresh_token.as_deref().is_some_and(|s| !valid(s)) {
        return Err(INVALID.into());
    }
    let ttl = token.expires_in.min(3600);
    Ok(Session {
        header: authorization(&token.access_token).ok_or(INVALID)?,
        expires: Instant::now() + Duration::from_secs(ttl - (ttl / 10).min(60)),
        refresh: token.refresh_token,
    })
}
