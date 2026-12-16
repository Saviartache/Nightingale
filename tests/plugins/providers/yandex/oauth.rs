use super::*;
use std::collections::BTreeMap;

#[test]
fn desktop_login_binds_code_to_the_application_and_loopback() {
    let id = "a".repeat(32);
    let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
    let url = authorize(&id, "state", verifier).unwrap();
    assert_eq!(
        url.origin().ascii_serialization(),
        "https://oauth.yandex.ru"
    );
    assert_eq!(url.path(), "/authorize");
    assert!(!url.as_str().contains(verifier));
    let args: BTreeMap<_, _> = url.query_pairs().collect();
    assert_eq!(args["response_type"], "code");
    assert_eq!(args["client_id"], id);
    assert_eq!(args["state"], "state");
    assert_eq!(args["redirect_uri"], pkce::REDIRECT);
    assert_eq!(args["code_challenge_method"], "S256");
    assert_eq!(
        args["code_challenge"],
        "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
    );
    assert!(authorize("a&redirect_uri=evil", "state", verifier).is_err());
}

#[test]
fn only_a_valid_nonexpired_grant_becomes_a_sensitive_music_header() {
    let valid = r#"{"token_type":"bearer","access_token":"fake-token","expires_in":123}"#;
    let header = decode(valid).unwrap();
    assert_eq!(header, "OAuth fake-token");
    assert!(header.is_sensitive());
    for bad in [
        valid.replace("123", "0"),
        valid.replace("bearer", "other"),
        valid.replace("fake-token", "bad token"),
        valid.replace("fake-token", ""),
        valid.replace("123", "-1"),
        r#"{"error":"private","error_description":"secret"}"#.into(),
    ] {
        let error = decode(&bad).unwrap_err();
        assert!(!error.contains("secret") && !error.contains("private"));
    }
}
