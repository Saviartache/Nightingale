use super::*;
use serde_json::json;

const INFO: &str = "https://storage.mds.yandex.net/file-download-info/abc.123/preview?ts=a&sign=b";

fn variant(kbps: u64, preview: bool) -> Value {
    json!({
        "codec": "mp3", "direct": false, "bitrateInKbps": kbps,
        "preview": preview, "downloadInfoUrl": INFO,
    })
}

#[test]
fn prefers_a_full_track_then_the_highest_available_bitrate() {
    let rows = json!([variant(320, true), variant(128, false), variant(192, false)]);
    let best = choose(&rows).unwrap();
    assert_eq!(best.bitrate, 192);
    assert!(!best.preview);
    assert_eq!(best.url.query(), Some("ts=a&sign=b&format=json"));
    let preview = choose(&json!([variant(128, true)])).unwrap();
    assert!(preview.preview);
    let source = preview.source("https://mds.storage.yandex.net/get-mp3/example".into());
    assert!(source.quality.contains("фрагмент"));
    assert!(matches!(
        source.playback,
        PlaybackSource::Preview("yandex", _)
    ));
    assert!(matches!(
        best.source("https://mds.storage.yandex.net/get-mp3/full".into())
            .playback,
        PlaybackSource::Direct("yandex", _)
    ));
    assert!(source.download.is_none());
    assert!(!format!("{source:?}").contains("get-mp3"));
}

#[test]
fn refuses_encrypted_unknown_or_untrusted_variants() {
    for (field, value) in [
        ("direct", json!(true)),
        ("codec", json!("flac-mp4")),
        ("preview", Value::Null),
        ("bitrateInKbps", json!(0)),
        ("downloadInfoUrl", json!(INFO.replace("https:", "http:"))),
        (
            "downloadInfoUrl",
            json!(INFO.replace(".net", ".net.evil.org")),
        ),
        (
            "downloadInfoUrl",
            json!(INFO.replace("file-download-info", "other")),
        ),
        ("downloadInfoUrl", json!(format!("{INFO}&format=xml"))),
    ] {
        let mut row = variant(128, false);
        row[field] = value;
        assert!(choose(&json!([row])).is_err());
    }
}

#[test]
fn manifest_cannot_replace_the_host_path_or_query() {
    let data = json!({
        "host":"mds.storage.yandex.net", "path":"/rmusic/abc-DEF_1/abc",
        "ts":"000662aaf6ebd4ee", "s":"123abc"
    });
    let raw = media_url(&data).unwrap();
    assert!(raw.starts_with("https://mds.storage.yandex.net/get-mp3/"));
    assert!(raw.ends_with("/000662aaf6ebd4ee/rmusic/abc-DEF_1/abc"));
    assert!(crate::network::stream_url(&raw).is_ok());
    for (key, value) in [
        ("host", "mds.storage.yandex.net@evil.org"),
        ("path", "/rmusic/../secret"),
        ("path", "/rmusic/foo?private=1"),
        ("path", "/rmusic/%2e%2e"),
        ("path", ""),
        ("ts", "../"),
        ("s", ""),
    ] {
        let mut invalid = data.clone();
        invalid[key] = value.into();
        assert!(media_url(&invalid).is_err());
    }
}
