use super::*;
use serde_json::json;

const ID: &str = "AbC_9-Fxy78";
const BASE: &str = "https://rr1.googlevideo.com/videoplayback";

fn video(width: u64, height: u64) -> Value {
    json!({
        "width":width,
        "height":height,
        "fps":30,
        "bitrate":2_000_000,
        "mimeType":r#"video/mp4; codecs="avc1.4d401f""#,
        "url":format!("{BASE}?size={height}"),
    })
}

fn muxed() -> Value {
    let mut format = video(640, 360);
    format["mimeType"] = json!(r#"video/mp4; codecs="avc1.42001E, mp4a.40.2""#);
    format["url"] = json!(format!("{BASE}?format=muxed"));
    format
}

fn response(formats: Vec<Value>) -> Value {
    json!({
        "playabilityStatus":{"status":"OK"},
        "videoDetails":{"videoId":ID},
        "streamingData":{"adaptiveFormats":formats},
    })
}

#[test]
fn prefers_a_bounded_adaptive_mp4_and_accepts_a_muxed_fallback() {
    let mut data = response(vec![video(640, 360), video(1280, 720), video(1920, 1080)]);
    data["streamingData"]["formats"] = json!([muxed()]);
    assert_eq!(select(&data).unwrap().query(), Some("size=720"));
    data["streamingData"]["adaptiveFormats"][1]["contentLength"] = json!("536870913");
    assert_eq!(select(&data).unwrap().query(), Some("size=360"));
    data["streamingData"]["adaptiveFormats"] = json!([video(720, 1280)]);
    assert_eq!(select(&data).unwrap().query(), Some("size=1280"));
    data["streamingData"]["adaptiveFormats"] = json!([]);
    assert_eq!(select(&data).unwrap().query(), Some("format=muxed"));
}

#[test]
fn rejects_protected_live_invalid_or_unavailable_video() {
    for key in [
        "signatureCipher",
        "cipher",
        "drmFamilies",
        "drmTrackType",
        "licenseInfos",
    ] {
        let mut item = video(1280, 720);
        item[key] = json!("required");
        assert!(select(&response(vec![item])).is_err());
    }
    let mut data = response(vec![video(1280, 720)]);
    data["streamingData"]["drmFamilies"] = json!(["protected"]);
    assert!(select(&data).is_err());
    let mut data = response(vec![video(1280, 720)]);
    data["videoDetails"]["isLive"] = json!(true);
    assert!(select(&data).is_err());
    let mut data = response(Vec::new());
    data["streamingData"]["serverAbrStreamingUrl"] = json!(BASE);
    let error = select(&data).unwrap_err();
    assert!(!error.contains("https"));
}

#[test]
fn rejects_untrusted_addresses_unknown_codecs_and_excessive_sizes() {
    for (field, invalid) in [
        ("url", json!("http://rr1.googlevideo.com/videoplayback")),
        ("url", json!("https://example.net/videoplayback")),
        (
            "url",
            json!("https://rr1.googlevideo.com.invalid/videoplayback"),
        ),
        ("url", json!("https://rr1.googlevideo.com/other")),
        (
            "url",
            json!("https://name@rr1.googlevideo.com/videoplayback"),
        ),
        ("mimeType", json!(r#"video/webm; codecs="vp9""#)),
        ("mimeType", json!(r#"audio/mp4; codecs="mp4a.40.2""#)),
        ("mimeType", json!(r#"video/mp4; codecs="av01.0.05M.08""#)),
        ("mimeType", json!(r#"video/mp4; codecs="avc1.invalid""#)),
        ("height", json!(u64::MAX)),
        ("width", json!(0)),
        ("fps", json!(1000)),
        ("bitrate", json!(u64::MAX)),
        ("contentLength", json!(u64::MAX)),
        ("contentLength", json!("broken")),
    ] {
        let mut item = video(1280, 720);
        item[field] = invalid;
        assert!(select(&response(vec![item])).is_err());
    }
}

#[tokio::test]
async fn rejects_mismatched_ids_before_network_requests() {
    let client = Client::new();
    let mut track = super::super::bookmark(ID);
    track.provider = "direct".into();
    assert!(source(&client, &track).await.is_err());
    track.provider = "youtube".into();
    track.id = "youtube:other".into();
    assert!(source(&client, &track).await.is_err());
    assert!(
        source(&client, &super::super::bookmark("invalid"))
            .await
            .is_err()
    );
}
