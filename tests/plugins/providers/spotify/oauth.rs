use super::*;

const ID: &str = "0123456789abcdef0123456789abcdef";
const TOKEN: &str = r#"{"access_token":"test-access","refresh_token":"test-refresh","token_type":"Bearer","expires_in":3600}"#;

impl Token {
    pub(in super::super) fn fixture() -> Self {
        decode(TOKEN, ID, None).unwrap()
    }
}

#[test]
fn pkce_uses_the_rfc7636_vector_and_never_discloses_the_verifier() {
    let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
    let url = authorize(ID, "streaming", "nonce", verifier).unwrap();
    assert_eq!(url.domain(), Some("accounts.spotify.com"));
    assert!(!url.as_str().contains(verifier));
    let args: std::collections::HashMap<_, _> = url.query_pairs().collect();
    assert_eq!(args["code_challenge_method"], "S256");
    assert_eq!(
        args["code_challenge"],
        "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
    );
    assert_eq!(args["state"], "nonce");
    assert_eq!(args["redirect_uri"], REDIRECT);
    assert_eq!(random().unwrap().len(), 43);
    assert!(authorize("x&redirect_uri=http://a", "streaming", "a", "b").is_err());
}

#[cfg(feature = "desktop")]
#[tokio::test]
async fn remembers_only_refresh_grants_and_updates_both_when_the_catalog_rotates() {
    let temp = tempfile::tempdir().unwrap();
    let storage = crate::storage::Storage::at(temp.path().join("store")).unwrap();
    let grant = crate::storage::AccountGrant::testing(&storage, "spotify");
    let mut catalog = Token::fixture();
    let mut player = Token::fixture();
    player.refresh = "other-refresh".into();
    catalog.remember_player(&mut player);
    catalog.save(grant.clone()).await.unwrap();
    let read = |bytes: &[u8]| serde_json::from_slice::<serde_json::Value>(bytes).unwrap();
    let saved = read(&grant.load().await.unwrap());
    assert_eq!(saved["catalog"], "test-refresh");
    assert_eq!(saved["playback"], "other-refresh");
    assert!(!saved.to_string().contains("test-access"));
    let mut fresh = Token::fixture();
    fresh.refresh = "updated".into();
    catalog.replace(fresh).await.unwrap();
    let saved = read(&grant.load().await.unwrap());
    assert_eq!(saved["catalog"], "updated");
    assert_eq!(saved["playback"], "other-refresh");
    let marks = Marks {
        given: false,
        told: true,
    };
    catalog.mark(marks).await.unwrap();
    let saved = read(&grant.load().await.unwrap());
    assert_eq!(saved["marks"]["told"], true);
    assert_eq!(saved["catalog"], "updated");
    // Records of earlier versions have no marks.
    let old = format!(r#"{{"client_id":"{ID}","catalog":"a","playback":null}}"#);
    let old: saved::Saved<'_> = serde_json::from_str(&old).unwrap();
    assert_eq!(old.marks, Marks::default());
    // A second grant with the same client ID must be rejected before any HTTP request.
    assert!(matches!(
        Token::restore(&Client::new(), &grant, ID).await,
        Err(Error::Revoked)
    ));
}

#[tokio::test]
async fn access_is_redacted_and_refresh_can_rotate_or_reuse_the_refresh_token() {
    let mut token = Token::fixture();
    let header = token.current(&Client::new(), None).await.unwrap();
    assert_eq!(header, "Bearer test-access");
    assert!(header.is_sensitive());
    assert!(!format!("{header:?}").contains("test-access"));
    let raw = r#"{"access_token":"new","token_type":"Bearer","expires_in":3600}"#;
    assert!(decode(raw, ID, None).is_err());
    assert_eq!(decode(raw, ID, Some("old")).unwrap().refresh, "old");
    assert_eq!(
        decode(TOKEN, ID, Some("old")).unwrap().refresh,
        "test-refresh"
    );
    for bad in [
        TOKEN.replace("3600", "0"),
        TOKEN.replace("Bearer", "Other"),
        TOKEN.replace("test-access", "invalid value"),
        TOKEN.replace("test-refresh", ""),
    ] {
        assert!(decode(&bad, ID, None).is_err());
    }
}
