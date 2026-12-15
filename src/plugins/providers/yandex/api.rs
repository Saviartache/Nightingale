use super::{Call, ProviderAccount, web};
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
    fn signed_in(&self) -> bool {
        self.session().header.is_some()
    }

    fn open_oauth(&self) -> Call<'static, ()> {
        Box::pin(async {
            let id = std::env::var("NIGHTINGALE_YANDEX_CLIENT_ID").ok();
            web::open(oauth_url(id.as_deref())?).await
        })
    }

    fn sign_in(&self, token: String) -> Call<'static, ()> {
        let api = self.clone();
        let revision = {
            let mut session = self.session();
            session.revision = session.revision.wrapping_add(1);
            session.revision
        };
        Box::pin(async move {
            let header = authorization(&token)?;
            drop(token);
            if api.session().revision != revision {
                return Err("Вход отменён".into());
            }
            let request = api.request("/account/status", &[], header.clone());
            let response = web::fetch(request, "Вход в Яндекс Музыку", 256 * 1024).await?;
            api.connect(revision, header, &decode(&response)?)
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

fn authorization(token: &str) -> Result<HeaderValue, String> {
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
