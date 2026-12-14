use super::browser::{callback, challenge, consent_url, read};
use super::vault::{Desktop, Grant};
use super::{Account, SCOPE, Session, decode_tokens};
use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt, duplex};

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
    let url = consent_url("id", redirect, "nonce", &proof);
    assert_eq!(url.domain(), Some("accounts.google.com"));
    assert!(!url.as_str().contains(verifier));
    let params = url
        .query_pairs()
        .collect::<std::collections::BTreeMap<_, _>>();
    assert_eq!(params["state"], "nonce");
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
