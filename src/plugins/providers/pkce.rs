mod callback;

use super::web;
use base64::prelude::{BASE64_URL_SAFE_NO_PAD, Engine};
use reqwest::{Client, Response, Url, header};
use sha2::{Digest, Sha256};
use std::{net::Ipv4Addr, time::Duration};
use tokio::net::TcpListener;

pub(super) const REDIRECT: &str = "http://127.0.0.1:8989/login";

pub(super) fn random() -> Result<String, String> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(|_| "Не удалось запустить вход в браузере")?;
    Ok(BASE64_URL_SAFE_NO_PAD.encode(bytes))
}

pub(super) fn authorize(
    mut url: Url,
    id: &str,
    state: &str,
    verifier: &str,
) -> Result<Url, String> {
    if id.len() != 32 || !id.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err("Проверьте Client ID приложения".into());
    }
    let challenge = BASE64_URL_SAFE_NO_PAD.encode(Sha256::digest(verifier));
    url.query_pairs_mut()
        .append_pair("response_type", "code")
        .append_pair("client_id", id)
        .append_pair("redirect_uri", REDIRECT)
        .append_pair("state", state)
        .append_pair("code_challenge_method", "S256")
        .append_pair("code_challenge", &challenge);
    Ok(url)
}

pub(super) async fn receive(url: Url, state: &str) -> Result<String, String> {
    let redirect = Url::parse(REDIRECT).expect("fixed loopback callback");
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, redirect.port().unwrap()))
        .await
        .map_err(|_| "Порт 8989 для входа занят")?;
    web::open(url).await?;
    tokio::time::timeout(Duration::from_secs(180), callback::receive(listener, state))
        .await
        .map_err(|_| "Время входа в браузере истекло")?
}

pub(super) async fn exchange(
    client: &Client,
    endpoint: &'static str,
    fields: &[(&str, &str)],
) -> reqwest::Result<Response> {
    let mut form = Url::parse("about:blank").expect("static URL");
    form.query_pairs_mut().extend_pairs(fields);
    client
        .post(endpoint)
        .timeout(Duration::from_secs(15))
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(form.query().expect("form fields").to_owned())
        .send()
        .await
}
