use super::{Call, PlaybackAccess, ProviderAccount, Refusal, access::Access, links, oauth, web};
use crate::core::{Track, engine::retry::retry_after};
use crate::i18n::Language;
use librespot_core::{Session, SessionConfig, authentication::Credentials};
use reqwest::{Client, StatusCode, Url, header};
use serde_json::Value;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tokio::time::{sleep, timeout};

#[cfg(test)]
#[path = "../../../../tests/plugins/providers/spotify/api.rs"]
mod tests;

pub(super) const LOGIN: &str = "Войдите в Spotify с подпиской";
const CANCELLED: &str = "Вход отменён";
const INVALID: &str = "Spotify вернул некорректный ответ";
const OFFLINE: &str = "Не удалось подключиться к Spotify";
// A longer rest is reported instead of holding up the page.
const SHORT_REST: Duration = Duration::from_secs(5);

pub(super) struct Connected {
    pub session: Session,
    pub access: Arc<Access>,
    pub catalog: tokio::sync::Mutex<oauth::Token>,
}

#[derive(Default)]
struct State {
    revision: u64,
    user: Option<Arc<Connected>>,
}

#[derive(Clone)]
pub(super) struct Api {
    client: Client,
    state: Arc<Mutex<State>>,
}

impl Api {
    pub fn new(client: Client) -> Self {
        Self {
            client,
            state: Arc::default(),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn next_login(&self) -> u64 {
        let mut state = self.state();
        state.revision = state.revision.wrapping_add(1);
        state.revision
    }

    pub fn user(&self) -> Result<Arc<Connected>, String> {
        self.state()
            .user
            .as_ref()
            .filter(|user| !user.session.is_invalid())
            .cloned()
            .ok_or_else(|| LOGIN.into())
    }

    pub fn ensure_current(&self, user: &Arc<Connected>) -> Result<(), String> {
        if Arc::ptr_eq(&self.user()?, user) {
            Ok(())
        } else {
            Err(CANCELLED.into())
        }
    }

    pub async fn get(&self, path: &str, query: &[(&str, &str)]) -> Result<Value, String> {
        let user = self.user()?;
        let response = fetch(&self.client, &user.catalog, path, query).await;
        self.ensure_current(&user)?;
        if matches!(response, Err(oauth::Error::Revoked)) {
            self.revoke(&user);
        }
        response.map_err(oauth::Error::message)
    }

    fn revoke(&self, user: &Arc<Connected>) {
        let mut state = self.state();
        if state.user.as_ref().is_some_and(|u| Arc::ptr_eq(u, user)) {
            user.session.shutdown();
            state.user = None;
        }
    }

    fn install(&self, revision: u64, user: Connected) -> Result<(), String> {
        let mut state = self.state();
        if state.revision != revision || !premium(&user.session) {
            user.session.shutdown();
            return Err(CANCELLED.into());
        }
        if let Some(old) = state.user.replace(Arc::new(user)) {
            old.session.shutdown();
        }
        Ok(())
    }
}

impl ProviderAccount for Api {
    #[cfg(feature = "desktop")]
    fn remember(&self, grant: crate::storage::AccountGrant) -> Call<'static, ()> {
        let user = self.user();
        Box::pin(async move { user?.catalog.lock().await.save(grant).await })
    }

    #[cfg(feature = "desktop")]
    fn restore(&self, grant: crate::storage::AccountGrant) -> Call<'static, ()> {
        let revision = self.next_login();
        let api = self.clone();
        Box::pin(async move {
            let config = SessionConfig::default();
            if api.state().revision != revision {
                return Err(CANCELLED.into());
            }
            let result = oauth::Token::restore(&api.client, &grant, &config.client_id).await;
            if matches!(result, Err(oauth::Error::Revoked)) {
                grant.erase().await?;
            }
            let (catalog, player) = result.map_err(oauth::Error::message)?;
            let user = attach(&api.client, config, catalog, player, None).await?;
            api.install(revision, user)
        })
    }

    fn signed_in(&self) -> bool {
        self.state()
            .user
            .as_ref()
            .is_some_and(|user| !user.session.is_invalid())
    }

    fn browser_sign_in(&self) -> bool {
        true
    }

    fn open_oauth(&self) -> Call<'static, ()> {
        Box::pin(async {
            web::open(Url::parse("https://developer.spotify.com/dashboard").unwrap()).await
        })
    }

    fn sign_in(&self, client_id: String) -> Call<'static, ()> {
        self.sign_in_localized(client_id, Language::default())
    }

    fn sign_in_localized(&self, client_id: String, lang: Language) -> Call<'static, ()> {
        let api = self.clone();
        let revision = self.next_login();
        Box::pin(async move {
            if api.state().revision != revision {
                return Err(CANCELLED.into());
            }
            let user = connect(&api.client, client_id.trim(), lang).await?;
            api.install(revision, user)
        })
    }

    fn sign_out(&self) {
        let mut state = self.state();
        state.revision = state.revision.wrapping_add(1);
        if let Some(user) = state.user.take() {
            user.session.shutdown();
        }
    }

    fn refusal(&self, track: &Track) -> Option<Refusal> {
        let id = links::track_id(&track.id)?;
        self.user().ok()?.access.refusal(id)
    }

    fn playback_closed(&self) -> bool {
        self.user().is_ok_and(|user| user.access.closed())
    }

    fn check_playback(&self, again: bool) -> Option<Call<'static, PlaybackAccess>> {
        Some(Box::pin(super::check::playback(self.clone(), again)))
    }

    fn open_refusal_help(&self) -> Call<'static, ()> {
        Box::pin(async {
            let url = "https://github.com/librespot-org/librespot/issues/1649";
            web::open(Url::parse(url).unwrap()).await
        })
    }
}

pub(super) fn premium(session: &Session) -> bool {
    !session.is_invalid() && session.get_user_attribute("type").as_deref() == Some("premium")
}

async fn connect(client: &Client, catalog_id: &str, lang: Language) -> Result<Connected, String> {
    let config = SessionConfig::default();
    let separate = !catalog_id.is_empty() && catalog_id != config.client_id;
    let token = if separate {
        oauth::login(
            client,
            catalog_id,
            "user-top-read playlist-read-private",
            lang,
        )
        .await?
    } else {
        oauth::login(
            client,
            &config.client_id,
            "streaming user-top-read playlist-read-private",
            lang,
        )
        .await?
    };
    attach(client, config, token, None, separate.then_some(lang)).await
}

async fn attach(
    client: &Client,
    config: SessionConfig,
    token: oauth::Token,
    player: Option<oauth::Token>,
    authorize_player: Option<Language>,
) -> Result<Connected, String> {
    let mut catalog = tokio::sync::Mutex::new(token);
    let profile = fetch(client, &catalog, "/v1/me", &[])
        .await
        .map_err(oauth::Error::message)?;
    let id = profile["id"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or(INVALID)?;
    let player = if let Some(lang) = authorize_player {
        Some(oauth::login(client, &config.client_id, "streaming", lang).await?)
    } else {
        player
    };
    let access = if let Some(mut player) = player {
        #[cfg(feature = "desktop")]
        catalog.get_mut().remember_player(&mut player);
        std::mem::take(&mut player.access)
    } else {
        catalog.get_mut().access.clone()
    };
    let session = timeout(Duration::from_secs(35), listen(config, access))
        .await
        .map_err(|_| "Истекло время подключения к Spotify")??;
    if session.username() != id {
        session.shutdown();
        return Err("Для каталога и плеера выберите один аккаунт Spotify".into());
    }
    Ok(Connected {
        session,
        access: Arc::default(),
        catalog,
    })
}

async fn listen(config: SessionConfig, access: String) -> Result<Session, String> {
    // Both ring and aws-lc are linked. The native streaming client needs an explicit default.
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    }
    let session = Session::new(config, None);
    session
        .connect(Credentials::with_access_token(access), false)
        .await
        .map_err(|_| "Spotify не подтвердил доступ к плееру. Проверьте подписку Premium")?;
    // The Web API omits subscription status for personal apps. The session gets it asynchronously.
    while !session.is_invalid() && session.get_user_attribute("type").is_none() {
        sleep(Duration::from_millis(50)).await;
    }
    if !premium(&session) {
        session.shutdown();
        return Err(LOGIN.into());
    }
    Ok(session)
}

fn endpoint(path: &str, query: &[(&str, &str)]) -> Result<Url, String> {
    if !path.starts_with("/v1/")
        || path[4..]
            .split('/')
            .any(|p| p.is_empty() || !p.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
    {
        return Err(INVALID.into());
    }
    let mut url = Url::parse("https://api.spotify.com").unwrap();
    url.set_path(path);
    if !query.is_empty() {
        url.query_pairs_mut().extend_pairs(query);
    }
    Ok(url)
}

async fn fetch(
    client: &Client,
    token: &tokio::sync::Mutex<oauth::Token>,
    path: &str,
    query: &[(&str, &str)],
) -> Result<Value, oauth::Error> {
    let url = endpoint(path, query)?;
    let mut rejected = None;
    let mut rested = false;
    loop {
        let auth = token
            .lock()
            .await
            .current(client, rejected.as_ref())
            .await?;
        let request = client
            .get(url.clone())
            .header(header::AUTHORIZATION, auth.clone())
            .timeout(Duration::from_secs(15));
        let response = crate::network::get(request)
            .await
            .map_err(|_| OFFLINE.to_owned())?;
        match response.status() {
            StatusCode::UNAUTHORIZED if rejected.is_none() => rejected = Some(auth),
            StatusCode::UNAUTHORIZED => return Err(oauth::Error::Revoked),
            StatusCode::FORBIDDEN if path == "/v1/me" => {
                return Err(oauth::Error::Request(
                    "Нет доступа к каталогу Spotify. Укажите свой Client ID при входе".into(),
                ));
            }
            StatusCode::FORBIDDEN => {
                return Err(oauth::Error::Request(
                    "Spotify ограничил доступ к этому разделу".into(),
                ));
            }
            StatusCode::TOO_MANY_REQUESTS => {
                if let Some(rest) = retry_after(&response).filter(|&t| !rested && t <= SHORT_REST) {
                    rested = true;
                    sleep(rest).await;
                    continue;
                }
                return Err(oauth::Error::Request(
                    "Лимит запросов Spotify исчерпан. Повторите позже".into(),
                ));
            }
            _ => {
                let raw = web::body(response, "Spotify", 4 * 1024 * 1024).await?;
                return serde_json::from_str(&raw)
                    .map_err(|_| oauth::Error::Request(INVALID.into()));
            }
        }
    }
}
