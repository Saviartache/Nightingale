use super::{AudioSource, Client, PlaybackSource, metadata, source, sources};
use serde_json::{Value, json};

const ID: &str = "AbC_9-Fxy78";
const URL: &str = "https://rr1.googlevideo.com/videoplayback?itag=140&expire=1234";

fn parse(data: &Value, id: &str) -> Result<Vec<AudioSource>, String> {
    super::parse(data, id, |data, _| sources(data, Client::new()))
}

fn audio(rate: u64) -> Value {
    json!({
        "url": URL,
        "mimeType": r#"audio/mp4; codecs="mp4a.40.2""#,
        "bitrate": rate,
    })
}

fn response(formats: Vec<Value>) -> Value {
    json!({
        "playabilityStatus": { "status": "OK" },
        "videoDetails": {"videoId": ID, "title": "Track", "author": "Channel", "lengthSeconds": "123"},
        "streamingData": { "adaptiveFormats": formats },
    })
}

#[test]
fn direct_aac_streams_are_ranked_and_preserved() {
    let data = response(vec![audio(48000), audio(128000), audio(128000)]);
    let track = metadata(&data, ID);
    assert_eq!(track.title, "Track");
    assert_eq!(track.duration_ms, 123000);
    let streams = parse(&data, ID).unwrap();
    assert_eq!(streams.len(), 2);
    assert_eq!(streams[0].quality, "128 кбит/с");
    assert_eq!(streams[0].download.as_deref(), Some(URL));
    assert_eq!(
        streams[0].playback,
        PlaybackSource::Direct("youtube", URL.into())
    );
    assert!(!format!("{streams:?}").contains("expire"));
}

#[test]
fn sabr_with_an_untrusted_url_reports_the_limitation() {
    let mut item = audio(128000);
    item.as_object_mut().unwrap().remove("url");
    let mut data = response(vec![item]);
    data["streamingData"]["serverAbrStreamingUrl"] = json!("https://example.org/");
    let err = parse(&data, ID).unwrap_err();
    assert!(err.contains("SABR"));
    assert!(!err.contains("https"));
}

#[test]
fn unavailable_protected_or_mismatched_media_stay_inaccessible() {
    let mut data = response(vec![audio(128000)]);
    assert!(parse(&data, "xyzxyzxyz00").is_err());
    data["playabilityStatus"]["status"] = json!("LOGIN_REQUIRED");
    assert!(parse(&data, ID).is_err());
    for field in ["signatureCipher", "cipher", "drmFamilies", "drmTrackType"] {
        let mut item = audio(128000);
        item[field] = json!("required");
        assert!(parse(&response(vec![item]), ID).is_err());
    }
}

#[test]
fn audio_requires_a_valid_cdn_and_supported_codec() {
    for address in [
        "http://rr1.googlevideo.com/videoplayback",
        "https://example.net/videoplayback",
        "https://rr1.googlevideo.com.invalid/videoplayback",
        "https://rr1.googlevideo.com/other",
        "https://name@rr1.googlevideo.com/videoplayback",
    ] {
        let mut item = audio(128000);
        item["url"] = json!(address);
        assert!(source(&item).is_none());
    }
    let mut item = audio(128000);
    item["mimeType"] = json!("audio/webm");
    assert!(source(&item).is_none());
}
