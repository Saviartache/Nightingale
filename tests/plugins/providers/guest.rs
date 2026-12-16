use super::*;
use serde_json::json;

const ID: &str = "aqz-KE-bpKQ";

#[test]
fn only_reads_visitor_context_from_structured_player_data() {
    let html =
        r#"<script>ytcfg.set({"one": 1});ytcfg.set({"VISITOR_DATA":"sample_1%3D"});</script>"#;
    assert_eq!(visitor(&Value::Null, html).as_deref(), Some("sample_1%3D"));
    let nested = r#"ytcfg.set({"INNERTUBE_CONTEXT":{"client":{"visitorData":"guest-1"}}});"#;
    assert_eq!(visitor(&Value::Null, nested).as_deref(), Some("guest-1"));
    let data = json!({"responseContext":{"visitorData":"guest-2"}});
    assert_eq!(visitor(&data, "").as_deref(), Some("guest-2"));
    for bad in [
        r#"{"VISITOR_DATA":"sample"}"#,
        r#"ytcfg.set({"VISITOR_DATA":""});"#,
        r#"ytcfg.set({"VISITOR_DATA":"a\rb"});"#,
        r#"ytcfg.set({"VISITOR_DATA":"abc&x=1"});"#,
        r#"ytcfg.set({"VISITOR_DATA":"https://example.net"});"#,
    ] {
        assert!(visitor(&Value::Null, bad).is_none());
    }
    let oversized = json!({"responseContext":{"visitorData":"a".repeat(4097)}});
    assert!(visitor(&oversized, "").is_none());
}

#[test]
fn guest_request_is_scoped_to_the_public_player_and_selected_id() {
    let client = crate::network::client().unwrap();
    let req = request(&client, ID, "sample").build().unwrap();
    assert_eq!(req.url().as_str(), ENDPOINT);
    assert_eq!(req.method(), reqwest::Method::POST);
    assert_eq!(req.headers()[header::ACCEPT_ENCODING], "gzip");
    assert!(!req.headers().contains_key(header::COOKIE));
    assert!(!req.headers().contains_key(header::AUTHORIZATION));
    let bytes = req.body().unwrap().as_bytes().unwrap();
    let body: Value = serde_json::from_slice(bytes).unwrap();
    assert_eq!(body["videoId"], ID);
    assert_eq!(body["context"]["client"]["visitorData"], "sample");
    assert_eq!(body["context"]["client"]["clientName"], "VISIONOS");
    assert!(body.get("contentCheckOk").is_none());
    assert!(body.get("racyCheckOk").is_none());
}
