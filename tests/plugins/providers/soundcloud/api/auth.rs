use super::*;
use reqwest::header::AUTHORIZATION;

fn app() -> Application {
    let access = Access::new(None, Some("client".into()), Some("secret+value&=".into()));
    let Some(Access::Application(app)) = access else {
        panic!("valid client credentials");
    };
    app
}

#[test]
fn incomplete_or_invalid_credentials_cannot_enable_playback() {
    assert!(Access::new(None, None, None).is_none());
    assert!(Access::new(None, Some("id".into()), None).is_none());
    assert!(Access::new(None, Some("a:b".into()), Some("s".into())).is_none());
    for token in [
        "",
        "OAuth text",
        "test\r\nInjected: true",
        &"x".repeat(4097),
    ] {
        assert!(Access::new(Some(token.into()), None, None).is_none());
    }
}

#[tokio::test]
async fn supplied_token_wins_and_never_uses_an_app_for_renewal() {
    let client = Client::new();
    let creds = Access::new(Some("manual".into()), Some("id".into()), Some("s".into())).unwrap();
    let header = creds.header(&client, None).await.unwrap();
    assert!(header.is_sensitive());
    assert_eq!(header, "OAuth manual");
    assert!(creds.header(&client, Some(&header)).await.is_err());
}

#[test]
fn token_exchange_never_sends_secrets_as_query_parameters() {
    let app = app();
    let client = Client::new();
    let request = app.request(&client, None).build().unwrap();
    assert_eq!(request.url().as_str(), TOKEN);
    assert_eq!(request.method(), reqwest::Method::POST);
    let basic = &request.headers()[AUTHORIZATION];
    assert!(basic.is_sensitive() && basic.as_bytes().starts_with(b"Basic "));
    assert_eq!(
        request.body().unwrap().as_bytes().unwrap(),
        b"grant_type=client_credentials"
    );
    let request = app.request(&client, Some("refresh+token")).build().unwrap();
    assert_eq!(request.url().as_str(), TOKEN);
    assert!(!request.headers().contains_key(AUTHORIZATION));
    let payload = request.body().unwrap().as_bytes().unwrap();
    assert_eq!(payload, b"grant_type=refresh_token&client_id=client&client_secret=secret%2Bvalue%26%3D&refresh_token=refresh%2Btoken");
}

#[tokio::test(start_paused = true)]
async fn cache_refreshes_early_and_only_invalidates_the_rejected_token() {
    let token =
        decode(r#"{"access_token":"one","refresh_token":"next","expires_in":3600}"#).unwrap();
    assert!(token.header.is_sensitive());
    assert!(token.valid(None));
    assert!(token.valid(Some(&HeaderValue::from_static("OAuth old"))));
    assert!(!token.valid(Some(&token.header)));
    tokio::time::advance(Duration::from_secs(3599)).await;
    assert!(!token.valid(None));
}

#[test]
fn invalid_token_responses_do_not_echo_their_contents() {
    for body in [
        r#"{"access_token":"private","expires_in":0}"#,
        r#"{"access_token":"private\n","expires_in":3600}"#,
        r#"{"error":"private"}"#,
    ] {
        assert!(!decode(body).err().unwrap().contains("private"));
    }
}

#[tokio::test]
async fn concurrent_calls_share_a_cached_token_and_honor_cooldown_without_io() {
    let app = app();
    let client = Client::builder().https_only(true).build().unwrap();
    let token = decode(r#"{"access_token":"cached","expires_in":3600}"#).unwrap();
    app.cache.lock().await.session = Some(token);
    let stale = HeaderValue::from_static("OAuth old");
    let (a, b) = tokio::join!(
        app.authorize(&client, None),
        app.authorize(&client, Some(&stale))
    );
    assert_eq!(a.unwrap(), "OAuth cached");
    assert_eq!(b.unwrap(), "OAuth cached");
    let mut cache = app.cache.lock().await;
    cache.session = None;
    cache.retry_at = Some(Instant::now() + Duration::from_secs(60));
    drop(cache);
    assert!(app.authorize(&client, None).await.is_err());
}
