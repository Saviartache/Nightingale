use super::*;
use serde_json::json;

const CDN: &str =
    "https://playback.media-streaming.soundcloud.cloud/293/aac_160k/track/playlist.m3u8?Key=ok";

#[test]
fn authenticated_redirects_are_bound_to_the_requested_track() {
    let url = endpoint(293);
    assert_eq!(
        url.as_str(),
        "https://api.soundcloud.com/tracks/soundcloud:tracks:293/streams"
    );
    for suffix in ["abc-123/hls", "abc-123/", "abc-123"] {
        let target = Url::parse(&format!("{url}/{suffix}")).unwrap();
        assert!(redirect_allowed(&target, &url));
    }
    for raw in [
        "https://other.example/tracks/soundcloud:tracks:293/streams/abc/hls",
        "https://api.soundcloud.com/tracks/soundcloud:tracks:294/streams/abc/hls",
        "https://api.soundcloud.com/tracks/soundcloud:tracks:293/streams/abc/http",
        "https://api.soundcloud.com/tracks/soundcloud:tracks:293/streams/abc%2Fdef",
        "https://api.soundcloud.com/tracks/soundcloud:tracks:293/streams/abc?secret=k",
        "https://api.soundcloud.com/tracks/soundcloud:tracks:293/streams//hls",
        "https://api.soundcloud.com/me",
    ] {
        assert!(!redirect_allowed(&Url::parse(raw).unwrap(), &url));
    }
}

#[test]
fn final_urls_require_an_https_soundcloud_playlist() {
    assert_eq!(playlist(CDN).unwrap().as_str(), CDN);
    for raw in [
        CDN.replace("https:", "http:"),
        CDN.replace("https://", "https://user:pass@"),
        CDN.replace(".cloud/", ".cloud.invalid/"),
        CDN.replace(".cloud/", ".cloud:8443/"),
        CDN.replace(".m3u8", ".m4s"),
        format!("{CDN}#fragment"),
        format!("{CDN}\n"),
        "https://api.soundcloud.com/tracks/293/streams/abc".to_owned(),
    ] {
        assert!(playlist(&raw).is_err());
    }
}

#[tokio::test]
async fn only_aac_playlists_are_selected_in_quality_order() {
    let low = CDN.replace("_160k", "_96k");
    let mut streams = json!({
        "hls_aac_96_url": low,
        "hls_aac_160_url": CDN,
        "preview_mp3_128_url": "https://example.org/preview",
    });
    let client = Client::new();
    let header = HeaderValue::from_static("OAuth test");
    let url = endpoint(293);
    let result = select(&client, &url, &header, &streams.to_string())
        .await
        .unwrap();
    assert_eq!(
        result,
        [(playlist(CDN).unwrap(), 160), (playlist(&low).unwrap(), 96)]
    );
    streams["hls_aac_160_url"] = json!("https://example.org/private");
    let result = select(&client, &url, &header, &streams.to_string())
        .await
        .unwrap();
    assert_eq!(result, [(playlist(&low).unwrap(), 96)]);
    streams["hls_aac_96_url"] = json!(null);
    let error = select(&client, &url, &header, &streams.to_string())
        .await
        .unwrap_err();
    assert!(!error.contains("private"));
    let result = select(
        &client,
        &url,
        &header,
        r#"{"preview_mp3_128_url":"preview"}"#,
    )
    .await;
    assert!(result.is_err());
}

#[tokio::test]
async fn missing_credentials_or_invalid_identifiers_fail_before_io() {
    let api = Api(None);
    assert!(!api.configured());
    assert!(api.streams(&Client::new(), 293).await.is_err());
    let api = Api(auth::Access::new(Some("test".into()), None, None));
    assert!(api.configured());
    assert!(api.streams(&Client::new(), 0).await.is_err());
}
