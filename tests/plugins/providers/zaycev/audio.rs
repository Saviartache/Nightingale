use super::*;
use serde_json::json;

#[test]
fn playback_permission_never_grants_a_download() {
    let response = json!({"tracks":[{"id":123, "streaming":"ab123def", "download":false}]});
    assert_eq!(permit(&response, 123, Purpose::Play).unwrap(), "ab123def");
    assert!(permit(&response, 123, Purpose::Download).is_err());
    assert!(permit(&response, 124, Purpose::Play).is_err());
    for token in ["", "../../123", "test?", "123/abc"] {
        let response = json!({"tracks":[{"id":123, "download":token}]});
        assert!(permit(&response, 123, Purpose::Download).is_err());
    }
}

#[test]
fn regional_cdn_can_change_only_the_server() {
    let origin = "https://zaycev.cdn.zerocdn.com/key:123/track/1.mp3";
    let regional = "https://zaycev.maroon.zerocdn.com/key:123/track/1.mp3";
    assert_eq!(edge(origin, regional).unwrap(), regional);
    for url in [
        origin,
        "https://unrelated.maroon.zerocdn.com/key:123/track/1.mp3",
        "https://zaycev.maroon.zerocdn.com/other:123/track/1.mp3",
        "https://zaycev.maroon.zerocdn.com/key:123/track/2.mp3",
        "https://zaycev.maroon.zerocdn.com/key:123/track/1.mp3?redirect=1",
    ] {
        assert!(edge(origin, url).is_err());
    }
}

#[test]
fn media_handoff_is_limited_to_the_requested_recording() {
    let site = super::super::tests::provider().site();
    let allowed = "https://dl.zaycev.net/track_auth/123/example";
    assert!(handoff(&site, allowed, 123).is_ok());
    assert!(handoff(&site, allowed, 321).is_err());
    let bad = "https://dl.zaycev.net.invalid/track_auth/123/a";
    assert!(handoff(&site, bad, 123).is_err());
    let query = "https://dl.zaycev.net/track_auth/123/a?b=c";
    assert!(handoff(&site, query, 123).is_err());
    let new = "https://dl.music.example.org/track_auth/123/example";
    assert!(handoff(&site, new, 123).is_err());
    let base = Url::parse("https://music.example.org").unwrap();
    let mirror = Site::new(site.client.clone(), base);
    assert!(handoff(&mirror, new, 123).is_ok());
    assert!(handoff(&mirror, allowed, 123).is_ok());
    let url = "https://zaycev.cdn.zerocdn.com/example:2026121516/track/123.mp3";
    assert_eq!(media(url, 123).unwrap(), url);
    assert!(media(url, 321).is_err());
    for raw in [
        "https://zaycev.cdn.zerocdn.com.example.org/test/track/123.mp3",
        "http://zaycev.cdn.zerocdn.com/test/track/123.mp3",
        "https://zaycev.cdn.zerocdn.com//track/123.mp3",
        "https://zaycev.cdn.zerocdn.com/a/b/track/123.mp3",
        "https://zaycev.cdn.zerocdn.com/a/track/123.mp3?data=1",
        "https://zaycev.cdn.zerocdn.com/a/track/123.mp3/other",
    ] {
        assert!(media(raw, 123).is_err());
    }
}
