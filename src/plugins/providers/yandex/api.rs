use super::{Call, ProviderAccount, web};
use crate::i18n::Language;
use reqwest::header::{AUTHORIZATION, HeaderValue};
use reqwest::{Client, RequestBuilder, Url};
use serde_json::Value;
use std::sync::{Arc, Mutex, MutexGuard};

#[cfg(test)]
#[path = "../../../../tests/plugins/providers/yandex/api.rs"]
mod tests;

const API: &str = "https://api.music.yandex.net";
const INVALID: &str = "Яндекс Музыка вернула некорректный ответ";
const MAX_BYTES: usize = 8 * 1024 * 1024;

#[derive(Default)]
struct Session {
    revision: u64,
    header: Option<HeaderValue>,
}

#[derive(Clone)]
pub(super) struct Api {
    pub(super) client: Client,
    session: Arc<Mutex<Session>>,
}

impl Api {
    pub(super) fn new(client: Client) -> Self {
        Self {
            client,
            session: Arc::default(),
        }
    }

    fn session(&self) -> MutexGuard<'_, Session> {
        self.session.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn next_login(&self) -> u64 {
        let mut session = self.session();
        session.revision = session.revision.wrapping_add(1);
        session.revision
    }

    async fn authenticate(&self, revision: u64, header: HeaderValue) -> Result<(), String> {
        if self.session().revision != revision {
            return Err("Вход отменён".into());
        }
        let request = self.request("/account/status", &[], header.clone());
        let response = web::fetch(request, "Вход в Яндекс Музыку", 256 * 1024).await?;
        self.connect(revision, header, &decode(&response)?)
    }

    fn request(&self, path: &str, params: &[(&str, &str)], header: HeaderValue) -> RequestBuilder {
        let mut url = Url::parse(API).expect("static URL");
        url.set_path(path);
        if !params.is_empty() {
            url.query_pairs_mut().extend_pairs(params);
        }
        self.client.get(url).header(AUTHORIZATION, header)
    }

    pub(super) async fn get(&self, path: &str, params: &[(&str, &str)]) -> Result<Value, String> {
        let (revision, header) = {
            let session = self.session();
            let header = session
                .header
                .clone()
                .ok_or("Войдите в Яндекс Музыку в настройках провайдеров")?;
            (session.revision, header)
        };
        let request = self.request(path, params, header);
        let raw = web::fetch(request, "Яндекс Музыка", MAX_BYTES).await?;
        if self.session().revision != revision {
            return Err("Сеанс Яндекс Музыки изменился".into());
        }
        decode(&raw)
    }

    fn connect(&self, revision: u64, header: HeaderValue, result: &Value) -> Result<(), String> {
        let uid = &result["account"]["uid"];
        if uid.as_u64().unwrap_or_default() == 0
            && !uid.as_str().is_some_and(super::links::valid_id)
        {
            return Err("Яндекс Музыка не подтвердила вход. Проверьте OAuth-токен".into());
        }
        if result["plus"]["hasPlus"] != true {
            return Err(
                "Яндекс Музыка не подтвердила подписку Плюс. Проверьте аккаунт и права токена"
                    .into(),
            );
        }
        let mut session = self.session();
        if session.revision != revision {
            return Err("Вход отменён".into());
        }
        session.header = Some(header);
        Ok(())
    }
}

impl ProviderAccount for Api {
    #[cfg(feature = "desktop")]
    fn remember(&self, grant: crate::storage::AccountGrant) -> Call<'static, ()> {
        let header = self.session().header.clone();
        Box::pin(async move {
            let token = header
                .as_ref()
                .and_then(|h| h.as_bytes().strip_prefix(b"OAuth "))
                .ok_or("Сеанс Яндекс Музыки завершён")?;
            grant.save(zeroize::Zeroizing::new(token.to_vec())).await
        })
    }

    #[cfg(feature = "desktop")]
    fn restore(&self, grant: crate::storage::AccountGrant) -> Call<'static, ()> {
        let revision = self.next_login();
        let api = self.clone();
        Box::pin(async move {
            let bytes = grant.load().await?;
            let header = authorization(std::str::from_utf8(&bytes).map_err(|_| INVALID)?)?;
            drop(bytes);
            api.authenticate(revision, header).await
        })
    }

    fn signed_in(&self) -> bool {
        self.session().header.is_some()
    }

    #[cfg(feature = "desktop")]
    fn browser_sign_in(&self) -> bool {
        super::oauth::client_id().is_some()
    }

    fn open_oauth(&self) -> Call<'static, ()> {
        Box::pin(async {
            let id = std::env::var("NIGHTINGALE_YANDEX_CLIENT_ID").ok();
            web::open(oauth_url(id.as_deref())?).await
        })
    }

    fn sign_in(&self, token: String) -> Call<'static, ()> {
        self.sign_in_localized(token, Language::default())
    }

    fn sign_in_localized(&self, token: String, _lang: Language) -> Call<'static, ()> {
        let api = self.clone();
        let revision = self.next_login();
        #[cfg(feature = "desktop")]
        let token = zeroize::Zeroizing::new(token);
        Box::pin(async move {
            #[cfg(feature = "desktop")]
            if token.trim().is_empty() && api.browser_sign_in() {
                if api.session().revision != revision {
                    return Err("Вход отменён".into());
                }
                let header = super::oauth::login(&api.client, _lang).await?;
                return api.authenticate(revision, header).await;
            }
            let header = authorization(&token)?;
            drop(token);
            api.authenticate(revision, header).await
        })
    }

    fn sign_out(&self) {
        let mut session = self.session();
        session.revision = session.revision.wrapping_add(1);
        session.header = None;
    }
}

fn oauth_url(client_id: Option<&str>) -> Result<Url, String> {
    let Some(id) = client_id else {
        return Ok(Url::parse("https://yandex.ru/dev/id/doc/ru/tokens/debug-token").unwrap());
    };
    if id.len() != 32 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Проверьте NIGHTINGALE_YANDEX_CLIENT_ID".into());
    }
    let mut url = Url::parse("https://oauth.yandex.ru/authorize").unwrap();
    url.query_pairs_mut()
        .append_pair("response_type", "token")
        .append_pair("client_id", id)
        .append_pair("redirect_uri", "https://oauth.yandex.ru/verification_code");
    Ok(url)
}

pub(super) fn authorization(token: &str) -> Result<HeaderValue, String> {
    let token = token.trim();
    let error = "Введите только OAuth-токен Яндекс Музыки";
    if !(1..=4096).contains(&token.len())
        || !token
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
    {
        return Err(error.into());
    }
    let mut value = HeaderValue::from_str(&format!("OAuth {token}")).map_err(|_| error)?;
    value.set_sensitive(true);
    Ok(value)
}

fn decode(raw: &str) -> Result<Value, String> {
    let mut envelope: Value = serde_json::from_str(raw).map_err(|_| INVALID)?;
    if !envelope["error"].is_null() || envelope["result"].is_null() {
        return Err(INVALID.into());
    }
    Ok(envelope["result"].take())
}
