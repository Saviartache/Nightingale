use super::*;
use serde_json::json;

const INFO: &str = "https://storage.mds.yandex.net/file-download-info/abc.123/192?ts=a&sign=b";

fn variant(kbps: u64, preview: bool) -> Value {
    json!({
        "codec": "mp3", "direct": false, "bitrateInKbps": kbps,
        "preview": preview, "downloadInfoUrl": INFO,
    })
}

#[test]
fn plays_only_the_highest_bitrate_full_mp3_on_every_attempt() {
    let rows = json!([variant(320, true), variant(128, false), variant(192, false)]);
    let best = choose(&rows).unwrap();
    assert_eq!(best.bitrate, 192);
    assert_eq!(best.url.query(), Some("ts=a&sign=b&format=json"));
    let source = best.source("https://mds.storage.yandex.net/get-mp3/full".into());
    assert!(matches!(
        source.playback,
        PlaybackSource::Direct("yandex", _)
    ));
    assert_eq!(source.quality, "192 кбит/с");
    assert!(source.download.is_none());
    assert!(!format!("{source:?}").contains("get-mp3"));
    let mut full = variant(320, false);
    full["downloadInfoUrl"] = INFO.replace("file-download-info", "download-info").into();
    assert_eq!(
        choose(&json!([full, variant(128, true)])).unwrap().bitrate,
        320
    );
}

#[test]
fn a_preview_never_becomes_a_playable_source_even_after_a_full_response() {
    let preview = json!([variant(128, true)]);
    for _ in 0..2 {
        assert!(choose(&json!([variant(192, false)])).is_ok());
        let error = choose(&preview).err().unwrap();
        assert!(error.contains("фрагмент"));
        assert!(!error.contains("sign="));
    }
}

#[test]
fn refuses_encrypted_unknown_or_untrusted_variants() {
    for (field, value) in [
        ("direct", json!(true)),
        ("codec", json!("flac-mp4")),
        ("preview", Value::Null),
        ("quality", json!("smart_preview")),
        ("quality", json!("preview")),
        ("downloadInfoUrl", json!(INFO.replace("/192?", "/preview?"))),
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
    let mut alternate = data.clone();
    alternate["host"] = "storage.mds.yandex.net".into();
    assert_eq!(
        media_url(&alternate).unwrap(),
        raw.replace("mds.storage.", "storage.mds.")
    );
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
