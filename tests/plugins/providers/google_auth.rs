use super::browser::{callback, challenge, consent_url, read};
use super::client::{Configuration, Desktop};
use super::vault::{Grant, Stored};
use super::{Account, SCOPE, Session, decode_tokens, token_error};
use base64::prelude::{BASE64_STANDARD, Engine};
use serde_json::json;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt, duplex};

const BUILD_ID: &str = "build.apps.googleusercontent.com";
const RUNTIME_ID: &str = "runtime.apps.googleusercontent.com";

#[tokio::test]
async fn cancelled_login_stops_before_launching_the_browser_and_releases_the_lock() {
    let account = Account {
        configuration: Configuration::Missing,
        ..Account::default()
    };
    let (cancel, receiver) = tokio::sync::oneshot::channel();
    cancel.send(()).unwrap();
    let error = account.login(RUNTIME_ID, "", receiver).await.unwrap_err();
    assert!(error.contains("отменён"));
    assert!(account.session().is_none());
    assert!(account.changing.try_lock().is_ok());
}

#[tokio::test]
async fn configured_login_uses_the_project_client_without_mixing_credential_sources() {
    let built = (Some(BUILD_ID), Some("build-only"));
    let runtime = (Some(RUNTIME_ID), None);
    let config = Configuration::resolve(runtime, Some("ignored".into()), built);
    assert!(config.available());
    let desktop = config.read(BUILD_ID, "ignored").await.unwrap();
    assert_eq!(desktop.client_id, RUNTIME_ID);
    assert_eq!(desktop.client_secret, None);

    let bundled = Configuration::resolve((None, Some("ignored")), None, built);
    let desktop = bundled.read("", "").await.unwrap();
    assert_eq!(desktop.client_id, BUILD_ID);
    assert_eq!(desktop.client_secret.as_deref(), Some("build-only"));

    let public = Configuration::resolve((None, None), None, (Some(BUILD_ID), Some("")));
    assert_eq!(public.read("", "").await.unwrap().client_secret, None);
    let file = Configuration::resolve((None, None), Some("developer".into()), built);
    assert!(matches!(file, Configuration::File(_)));
}

#[test]
fn manual_setup_accepts_a_desktop_id_and_optional_secret_without_echoing_bad_input() {
    let desktop = Desktop::manual(&format!(" {RUNTIME_ID} "), " ").unwrap();
    assert_eq!(desktop.client_id, RUNTIME_ID);
    assert!(desktop.client_secret.is_none());
    let desktop = Desktop::manual(RUNTIME_ID, " abc-1 ").unwrap();
    assert_eq!(desktop.client_secret.as_deref(), Some("abc-1"));
    for (id, secret) in [
        ("bad.example.org", "sensitive"),
        (RUNTIME_ID, "sensitive\nbad"),
    ] {
        let error = Desktop::manual(id, secret).err().unwrap();
        assert!(!error.contains("sensitive"));
        assert!(!error.contains(id));
    }
}

#[test]
fn logout_only_preserves_the_public_id_and_legacy_grants_still_restore() {
    let data = json!({
        "desktop": {"client_id": RUNTIME_ID, "client_secret": "example"},
        "refresh_token": "private"
    });
    let Stored::Connected(grant) = Stored::decode(&serde_json::to_vec(&data).unwrap()).unwrap()
    else {
        panic!("expected a grant")
    };
    let hint = serde_json::to_vec(&grant.desktop.client_id).unwrap();
    assert!(matches!(Stored::decode(&hint), Ok(Stored::ClientId(id)) if id == RUNTIME_ID));
    assert!(Stored::decode(br#""not-google""#).is_err());
    assert!(Stored::decode(br#"{"client_id":"test.apps.googleusercontent.com"}"#).is_err());
}

#[tokio::test]
async fn missing_or_invalid_client_never_prompts_for_a_file_or_discloses_configuration() {
    for pair in [
        (None, None),
        (Some("not-google"), Some("sensitive")),
        (Some(RUNTIME_ID), Some("sensitive\ninvalid")),
    ] {
        let config = Configuration::resolve(pair, None, (None, None));
        assert!(!config.available());
        let error = config.read("", "").await.err().unwrap();
        assert!(!error.contains("sensitive"));
        assert!(!error.contains("JSON"));
        assert!(!error.contains("файл"));
    }
}

#[test]
fn desktop_credentials_accept_only_installed_google_clients() {
    let desktop =
        json!({"client_id":"test-id.apps.googleusercontent.com","client_secret":"example"});
    let file = |value| serde_json::to_vec(&value).unwrap();
    assert!(Desktop::parse(&file(json!({"installed":desktop}))).is_ok());
    assert!(Desktop::parse(&file(json!({"web":desktop}))).is_err());
    for bad in [
        "",
        ".apps.googleusercontent.com",
        "x.invalid",
        "x/y.apps.googleusercontent.com",
    ] {
        assert!(Desktop::parse(&file(json!({"installed":{"client_id":bad}}))).is_err());
    }
}

#[test]
fn pkce_matches_rfc7636_and_sensitive_values_stay_out_of_browser_url() {
    let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
    let proof = challenge(verifier);
    assert_eq!(proof, "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
    let redirect = "http://127.0.0.1:38001";
    let url = consent_url(BUILD_ID, redirect, "nonce", &proof);
    assert_eq!(url.scheme(), "https");
    assert_eq!(url.domain(), Some("accounts.google.com"));
    assert_eq!(url.path(), "/o/oauth2/v2/auth");
    assert!(!url.as_str().contains(verifier));
    let params = url
        .query_pairs()
        .collect::<std::collections::BTreeMap<_, _>>();
    assert_eq!(params["state"], "nonce");
    assert_eq!(params["client_id"], BUILD_ID);
    assert_eq!(params["response_type"], "code");
    assert_eq!(params["access_type"], "offline");
    assert!(!params.contains_key("client_secret"));
    assert_eq!(params["scope"], SCOPE);
    assert_eq!(params["redirect_uri"], redirect);
    assert_eq!(params["code_challenge_method"], "S256");
    assert_eq!(params["code_challenge"], proof);
}

#[test]
fn loopback_only_accepts_an_unambiguous_response_for_this_login() {
    let parse = |query: &str, host: &str| {
        let request = format!("GET /?{query} HTTP/1.1\r\nHost: {host}\r\n\r\n");
        callback(&request, "127.0.0.1:34001", "state1")
    };
    let host = "127.0.0.1:34001";
    let valid = "state=state1&code=4%2F123&scope=extra";
    assert_eq!(parse(valid, host).unwrap().unwrap(), "4/123");
    assert!(parse(valid, "foreign.invalid").is_none());
    assert!(
        parse("state=state1&error=access_denied", host)
            .unwrap()
            .is_err()
    );
    for invalid in [
        "state=other&code=123",
        "code=123",
        "state=state1&state=state1&code=123",
        "state=state1&code=123&code=456",
        "state=state1&code=123&error=denied",
        "state=state1&code=",
    ] {
        assert!(parse(invalid, host).is_none());
    }
}

#[test]
fn rejected_oauth_clients_get_actionable_errors_without_server_details() {
    let response = br#"{"error":"invalid_client","error_description":"private"}"#;
    let message = token_error(response);
    assert!(message.contains("Client ID"));
    assert!(message.contains("Client secret"));
    assert!(!message.contains("private"));
    assert!(!token_error(b"private").contains("private"));
}

#[test]
fn token_response_requires_read_permission_and_sane_expiry() {
    let mut token = json!({
        "access_token":"example", "token_type":"Bearer", "expires_in":3600,
        "refresh_token":"renew", "scope":SCOPE
    });
    let check = |v: &serde_json::Value| decode_tokens(&serde_json::to_vec(v).unwrap()).is_ok();
    assert!(check(&token));
    for (field, invalid) in [
        ("scope", json!("profile")),
        ("access_token", json!("x\nbad")),
        ("token_type", json!("invalid")),
        ("expires_in", json!(0)),
        ("expires_in", json!(u64::MAX)),
    ] {
        let old = token[field].take();
        token[field] = invalid;
        assert!(!check(&token));
        token[field] = old;
    }
}

#[tokio::test]
async fn desktop_consent_returns_to_a_single_ephemeral_loopback_listener() {
    use tokio::net::TcpStream;

    let (sender, receiver) = tokio::sync::oneshot::channel();
    let authorize = super::browser::authorize(BUILD_ID, async move |url| {
        sender.send(url).unwrap();
        Ok(())
    });
    let browser = async {
        let url = receiver.await.unwrap();
        assert_eq!(url.domain(), Some("accounts.google.com"));
        let params = url
            .query_pairs()
            .collect::<std::collections::BTreeMap<_, _>>();
        let host = params["redirect_uri"].strip_prefix("http://").unwrap();
        assert!(host.starts_with("127.0.0.1:"));
        let state = &params["state"];
        assert!(state.len() >= 43);
        for nonce in ["other", state.as_ref()] {
            let mut socket = TcpStream::connect(host).await.unwrap();
            let request = format!("GET /?code=ok&state={nonce} HTTP/1.1\r\nHost: {host}\r\n\r\n");
            socket.write_all(request.as_bytes()).await.unwrap();
            let mut response = String::new();
            socket.read_to_string(&mut response).await.unwrap();
            assert_eq!(response.starts_with("HTTP/1.1 200"), nonce == state);
        }
        (host.to_string(), params["code_challenge"].to_string())
    };
    let (authorization, (host, proof)) = tokio::join!(authorize, browser);
    let auth = authorization.unwrap();
    assert_eq!(auth.code, "ok");
    assert_eq!(challenge(&auth.verifier), proof);
    assert_eq!(auth.redirect, format!("http://{host}"));
    assert!(TcpStream::connect(host).await.is_err());
}

#[tokio::test]
async fn browser_redirect_handles_fragmented_reads_and_never_echoes_credentials() {
    let (mut client, socket) = duplex(24);
    let server = read(socket, "127.0.0.1:12345", "login-state");
    let browser = async {
        let request =
            b"GET /?code=private-code&state=login-state HTTP/1.1\r\nHost: 127.0.0.1:12345\r\n\r\n";
        client.write_all(request).await.unwrap();
        let mut response = String::new();
        client.read_to_string(&mut response).await.unwrap();
        response
    };
    let (result, response) = tokio::join!(server, browser);
    assert_eq!(result.unwrap().unwrap(), "private-code");
    assert!(response.starts_with("HTTP/1.1 200"));
    assert!(response.contains("Cache-Control: no-store"));
    assert!(response.contains("Referrer-Policy: no-referrer"));
    assert!(response.contains("history.replaceState"));
    let script = response.split_once("<script>").unwrap().1;
    let digest = BASE64_STANDARD.encode(Sha256::digest(script.split_once("</script>").unwrap().0));
    assert!(response.contains(&format!("script-src 'sha256-{digest}'")));
    assert!(response.contains("Nightingale"));
    assert!(!response.contains("private-code"));
    assert!(!response.contains("login-state"));
}

#[tokio::test]
async fn account_change_invalidates_cached_tokens_and_stale_catalog_requests() {
    let account = Account::default();
    let grant = Grant {
        desktop: Desktop {
            client_id: "example.apps.googleusercontent.com".into(),
            client_secret: None,
        },
        refresh_token: "unused".into(),
    };
    let bytes = serde_json::to_vec(&json!({
        "access_token":"example", "token_type":"Bearer", "expires_in":3600,
        "scope":SCOPE
    }))
    .unwrap();
    let access = decode_tokens(&bytes).unwrap().access();
    let session = Session::new(reqwest::Client::new(), grant, Some(access));
    account.replace(Some(session)).unwrap();
    let old = account.session().unwrap();
    assert_eq!(old.token(None).await.unwrap().as_ref(), "example");
    account.replace(None).unwrap();
    assert!(account.session().is_none());
    assert!(old.check().is_err());
    assert!(old.token(None).await.is_err());
}
