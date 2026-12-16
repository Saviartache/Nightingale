use super::super::pkce;
use super::{api::authorization, web};
use reqwest::{Client, Url, header::HeaderValue};
use serde::Deserialize;
use zeroize::Zeroizing;

#[cfg(test)]
#[path = "../../../../tests/plugins/providers/yandex/oauth.rs"]
mod tests;

const INVALID: &str = "Яндекс ID не подтвердил вход. Проверьте права приложения";

pub(super) fn client_id() -> Option<String> {
    std::env::var("NIGHTINGALE_YANDEX_CLIENT_ID")
        .ok()
        .or_else(|| option_env!("NIGHTINGALE_YANDEX_CLIENT_ID").map(str::to_owned))
        .filter(|s| !s.trim().is_empty())
}

fn authorize(id: &str, state: &str, verifier: &str) -> Result<Url, String> {
    let url = Url::parse("https://oauth.yandex.ru/authorize").expect("static URL");
    pkce::authorize(url, id, state, verifier)
}

pub(super) async fn login(
    client: &Client,
    lang: crate::i18n::Language,
) -> Result<HeaderValue, String> {
    let id = client_id().ok_or("Не задан NIGHTINGALE_YANDEX_CLIENT_ID")?;
    let state = pkce::random()?;
    let verifier = Zeroizing::new(pkce::random()?);
    let url = authorize(&id, &state, &verifier)?;
    let code = Zeroizing::new(pkce::receive(url, &state, lang).await?);
    let fields = [
        ("grant_type", "authorization_code"),
        ("code", code.as_str()),
        ("client_id", id.as_str()),
        ("code_verifier", verifier.as_str()),
    ];
    let response = pkce::exchange(client, "https://oauth.yandex.ru/token", &fields)
        .await
        .map_err(|_| "Не удалось подключиться к Яндекс ID")?;
    if matches!(response.status().as_u16(), 400 | 401 | 403) {
        return Err(INVALID.into());
    }
    let body = Zeroizing::new(web::body(response, "Яндекс ID", 32 * 1024).await?);
    decode(&body)
}

fn decode(raw: &str) -> Result<HeaderValue, String> {
    #[derive(Deserialize)]
    struct Response<'a> {
        token_type: &'a str,
        access_token: &'a str,
        expires_in: u64,
    }
    let value: Response<'_> = serde_json::from_str(raw).map_err(|_| INVALID)?;
    if !value.token_type.eq_ignore_ascii_case("bearer") || value.expires_in == 0 {
        return Err(INVALID.into());
    }
    authorization(value.access_token).map_err(|_| INVALID.into())
}
