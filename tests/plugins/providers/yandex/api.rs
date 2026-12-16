use super::*;

#[cfg(feature = "desktop")]
#[tokio::test]
async fn saved_yandex_access_requires_validation_and_respects_cancellation() {
    let temp = tempfile::tempdir().unwrap();
    let storage = crate::storage::Storage::at(temp.path().join("store")).unwrap();
    let grant = crate::storage::AccountGrant::testing(&storage, "yandex");
    let (provider, confirm) = crate::plugins::providers::YandexMusicProvider::with_test_login();
    assert!(provider.api.remember(grant.clone()).await.is_err());
    confirm();
    provider.api.remember(grant.clone()).await.unwrap();
    assert_eq!(grant.load().await.unwrap().as_slice(), b"test");
    provider.api.sign_out();
    let restore = provider.api.restore(grant.clone());
    provider.api.sign_out();
    assert_eq!(restore.await.unwrap_err(), "Вход отменён");
    assert!(!provider.api.signed_in());
    grant
        .save(zeroize::Zeroizing::new(b"bad value".to_vec()))
        .await
        .unwrap();
    assert!(provider.api.restore(grant).await.is_err());
    assert!(!provider.api.signed_in());
}
use serde_json::json;

#[test]
fn oauth_uses_only_yandex_hosts_and_never_takes_a_redirect_from_input() {
    let id = "a".repeat(32);
    let url = oauth_url(Some(&id)).unwrap();
    assert_eq!(url.domain(), Some("oauth.yandex.ru"));
    assert!(url.query_pairs().any(|(key, value)| {
        key == "redirect_uri" && value == "https://oauth.yandex.ru/verification_code"
    }));
    assert!(oauth_url(Some("bad&redirect_uri=https://evil.org")).is_err());
    assert_eq!(oauth_url(None).unwrap().domain(), Some("yandex.ru"));
}

#[tokio::test]
async fn sign_out_invalidates_even_an_unpolled_login() {
    let api = Api::new(Client::new());
    let pending = api.sign_in("fake-for-test".into());
    api.sign_out();
    assert_eq!(pending.await.unwrap_err(), "Вход отменён");
    assert!(!api.signed_in());
}

#[test]
fn oauth_header_stays_on_the_music_api_and_out_of_debug_output() {
    let value = authorization("  fake-for-test_123  ").unwrap();
    assert!(value.is_sensitive());
    let api = Api::new(Client::new());
    let req = api
        .request("//example.org/test", &[("text", "a & b")], value)
        .build()
        .unwrap();
    assert_eq!(req.url().domain(), Some("api.music.yandex.net"));
    assert_eq!(req.headers()[AUTHORIZATION], "OAuth fake-for-test_123");
    assert_eq!(req.url().query(), Some("text=a+%26+b"));
    assert!(!format!("{req:?}").contains("fake-for-test"));
    for bad in [
        "",
        "http://example.org",
        "OAuth fake",
        "abc\r\nsecond",
        &"x".repeat(4097),
    ] {
        assert!(authorization(bad).is_err());
    }
}

#[tokio::test]
async fn signed_out_requests_never_fall_back_to_guest_access() {
    let api = Api::new(Client::new());
    for path in ["/search", "/tracks/10994777/download-info"] {
        assert!(api.get(path, &[]).await.unwrap_err().contains("Войдите"));
    }
}

#[test]
fn no_guest_or_stale_response_can_install_a_token() {
    let api = Api::new(Client::new());
    let header = authorization("fake-for-test").unwrap();
    let user = json!({"account":{"uid":"42"}, "plus":{"hasPlus":true}});
    for value in [
        json!({"account":{"regionCode":"ru"}}),
        json!({"account":{"uid":0}, "plus":{"hasPlus":true}}),
        json!({"account":{"uid":42}, "plus":{"hasPlus":false}}),
        json!({"account":{"uid":42}, "permissions":{"values":["landing-play"]}}),
    ] {
        assert!(api.connect(0, header.clone(), &value).is_err());
        assert!(!api.signed_in());
    }
    api.connect(0, header.clone(), &user).unwrap();
    assert!(api.signed_in());
    api.sign_out();
    assert!(!api.signed_in());
    assert!(api.connect(0, header, &user).is_err());
    assert!(!api.signed_in());
}

impl super::super::YandexMusicProvider {
    pub(in super::super) fn signed_in_for_test() -> Self {
        let (provider, confirm) = Self::with_test_login();
        confirm();
        provider
    }

    pub(crate) fn with_test_login() -> (Self, impl Fn()) {
        let provider = Self::new(Client::new());
        let api = provider.api.clone();
        (provider, move || {
            let revision = api.session().revision;
            let account = json!({"account":{"uid":42}, "plus":{"hasPlus":true}});
            api.connect(revision, authorization("test").unwrap(), &account)
                .unwrap();
        })
    }
}

#[test]
fn malformed_responses_do_not_echo_the_server_body() {
    for raw in [
        r#"{"error":{"message":"private"}}"#,
        "private",
        r#"{"result":null}"#,
    ] {
        assert!(!decode(raw).unwrap_err().contains("private"));
    }
    assert_eq!(decode(r#"{"result":[1]}"#).unwrap(), json!([1]));
}
