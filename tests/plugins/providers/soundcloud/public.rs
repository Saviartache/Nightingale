use super::*;
use serde_json::json;

const APP: &str = "0123456789abcdef0123456789abcdef";
const URL: &str = "https://api-mobi.soundcloud.com/media/soundcloud:tracks:293/a-b/stream/hls";

fn variant(preset: &str) -> Value {
    json!({
        "preset": preset, "url": URL, "snipped": false, "duration": 213890,
        "format": {"protocol":"hls", "mime_type":"audio/mp4; codecs=\"mp4a.40.2\""}
    })
}

#[test]
fn selects_full_aac_in_quality_order_without_duplicate_requests() {
    let streams = Streams {
        transcodings: vec![variant("aac_96k"), variant("aac_160k"), variant("aac_96k")],
    };
    let variants = streams.variants(293, 213886, Some(APP), Some("a&b=c"));
    assert_eq!(variants.len(), 2);
    assert_eq!((variants[0].rate, variants[1].rate), (160, 96));
    assert_eq!(variants[0].endpoint.query_pairs().count(), 2);
    assert!(
        streams
            .variants(294, 213886, Some(APP), Some("a"))
            .is_empty()
    );
    assert!(streams.variants(293, 213886, None, Some("a")).is_empty());
    assert!(streams.variants(293, 213886, Some(APP), None).is_empty());
}

#[test]
fn rejects_snippets_foreign_urls_and_unsupported_transcodings() {
    for (field, bad) in [
        ("url", json!(URL.replace(".com/", ".com.example/"))),
        ("url", json!(URL.replace("a-b", "../private"))),
        ("url", json!(format!("{URL}?x=1"))),
        ("url", json!(URL.replace("https", "http"))),
        ("snipped", json!(true)),
        ("snipped", Value::Null),
        ("duration", json!(30000)),
        ("preset", json!("abr_sq")),
        ("format", json!({"protocol":"encrypted-hls"})),
    ] {
        let mut data = variant("aac_160k");
        data[field] = bad;
        let streams = Streams {
            transcodings: vec![data],
        };
        assert!(
            streams
                .variants(293, 213890, Some(APP), Some("a"))
                .is_empty()
        );
    }
}
