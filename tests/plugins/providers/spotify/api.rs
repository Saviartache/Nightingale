use super::*;
use crate::plugins::providers::SpotifyProvider;

fn connected() -> Connected {
    let session = Session::new(SessionConfig::default(), None);
    session.set_user_attribute("type", "premium");
    Connected {
        session,
        access: Arc::default(),
        catalog: tokio::sync::Mutex::new(oauth::Token::fixture()),
    }
}

impl SpotifyProvider {
    pub(in super::super) fn connected_api() -> (Self, Api) {
        let (provider, confirm) = Self::with_test_login();
        confirm();
        let api = provider.api.clone();
        (provider, api)
    }

    pub(crate) fn with_test_login() -> (Self, impl Fn()) {
        let provider = Self::new(Client::new());
        let api = provider.api.clone();
        (provider, move || {
            let revision = api.state().revision;
            api.install(revision, connected()).unwrap();
        })
    }
}

#[tokio::test]
async fn logout_and_free_accounts_cannot_enable_the_service() {
    let api = Api::new(Client::new());
    let login = api.sign_in(String::new());
    let revision = api.state().revision;
    api.sign_out();
    assert_eq!(login.await.unwrap_err(), CANCELLED);
    assert!(api.install(revision, connected()).is_err());
    let free = connected();
    free.session.set_user_attribute("type", "free");
    let revision = api.state().revision;
    assert!(api.install(revision, free).is_err());
    assert!(!api.signed_in());
    assert!(api.user().is_err());
    assert!(api.get("/v1/me", &[]).await.is_err());
}

#[test]
fn only_the_api_origin_can_receive_authorized_requests() {
    let url = endpoint("/v1/me/top/tracks", &[("q", "test /?#&")]).unwrap();
    assert_eq!(url.domain(), Some("api.spotify.com"));
    assert_eq!(url.query_pairs().next().unwrap().1, "test /?#&");
    for path in ["//other.site", "/v1//a", "/v1/../q", "/v1/a?b=c", "/me"] {
        assert!(endpoint(path, &[]).is_err());
    }
}

#[tokio::test]
async fn revoked_access_cannot_disable_a_newer_login() {
    let (spotify, confirm) = SpotifyProvider::with_test_login();
    confirm();
    let old = spotify.api.user().unwrap();
    confirm();
    assert!(old.session.is_invalid());
    spotify.api.revoke(&old);
    assert!(spotify.api.signed_in());
    let current = spotify.api.user().unwrap();
    spotify.api.revoke(&current);
    assert!(current.session.is_invalid());
    assert!(!spotify.api.signed_in());
}
