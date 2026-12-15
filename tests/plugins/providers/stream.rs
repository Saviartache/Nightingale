use super::{
    AudioSource, Client, PlaybackSource, Selection, guest_audio, metadata, source, sources,
};
use serde_json::{Value, json};

const ID: &str = "AbC_9-Fxy78";
const URL: &str = "https://rr1.googlevideo.com/videoplayback?itag=140&expire=1234";

fn parse(data: &Value, id: &str) -> Result<Vec<AudioSource>, String> {
    super::validate(data, id)?;
    match sources(data, "", Client::new())? {
        Selection::Ready(tracks) => Ok(tracks),
        Selection::Guest { .. } => panic!("missing guest context"),
    }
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
fn watch_without_a_direct_url_negotiates_audio_only_for_public_aac() {
    let html = r#"ytcfg.set({"INNERTUBE_CONTEXT":{"client":{"visitorData":"guest"}}});"#;
    let client = Client::new();
    let mut format = audio(128000);
    let mut data = response(vec![format.clone()]);
    assert!(matches!(
        sources(&data, html, client.clone()),
        Ok(Selection::Ready(_))
    ));
    format.as_object_mut().unwrap().remove("url");
    data = response(vec![format.clone()]);
    let Ok(Selection::Guest { visitor, fallback }) = sources(&data, html, client.clone()) else {
        panic!("no player request for public AAC");
    };
    assert_eq!(visitor, "guest");
    let tracks = guest_audio(Ok(response(vec![audio(128000)])), ID, &client, fallback).unwrap();
    assert_eq!(tracks[0].download.as_deref(), Some(URL));

    format["drmFamilies"] = json!(["protected"]);
    assert!(sources(&response(vec![format]), html, client).is_err());
}

#[test]
fn guest_refusal_or_wrong_id_cannot_fall_back_to_the_watch_stream() {
    let client = Client::new();
    let fallback = parse(&response(vec![audio(128000)]), ID).unwrap();
    let mut reply = response(vec![]);
    let resolve = |data: &Value| guest_audio(Ok(data.clone()), ID, &client, Ok(fallback.clone()));
    assert_eq!(resolve(&reply).unwrap()[0].download.as_deref(), Some(URL));
    reply["playabilityStatus"]["status"] = json!("LOGIN_REQUIRED");
    assert!(resolve(&reply).is_err());
    reply["playabilityStatus"]["status"] = json!("OK");
    reply["videoDetails"]["videoId"] = json!("xBC_9-Fxy78");
    assert!(resolve(&reply).is_err());
    reply["videoDetails"]["videoId"] = json!(ID);
    reply["streamingData"]["licenseInfos"] = json!([]);
    assert!(resolve(&reply).is_err());
}

#[test]
fn only_transport_failure_can_reuse_a_previously_validated_stream() {
    use super::guest::Error;
    let client = Client::new();
    let fallback = parse(&response(vec![audio(128000)]), ID).unwrap();
    let failed = || Err(Error::Transport("connection reset"));
    let tracks = guest_audio(failed(), ID, &client, Ok(fallback.clone())).unwrap();
    assert_eq!(tracks[0].download.as_deref(), Some(URL));
    let denied = Err(Error::Player("HTTP 403".into()));
    assert_eq!(
        guest_audio(denied, ID, &client, Ok(fallback)).unwrap_err(),
        "HTTP 403"
    );
    assert_eq!(
        guest_audio(failed(), ID, &client, Err("no backup".into())).unwrap_err(),
        "connection reset"
    );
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
fn sized_aac_uses_bounded_ranges_and_reports_duration() {
    let mut item = audio(128000);
    item["contentLength"] = json!("10271496");
    item["approxDurationMs"] = json!("634624");
    let mut boost = item.clone();
    boost["isVb"] = json!(true);
    boost["url"] = json!("https://rr1.googlevideo.com/videoplayback?boost=1");
    let streams = parse(&response(vec![boost, item]), ID).unwrap();
    let PlaybackSource::Segments(stream) = &streams[0].playback else {
        panic!("direct fragmented AAC must not be scanned as a seekable file");
    };
    assert_eq!(stream.0.size(), 10271496);
    assert_eq!(stream.0.duration_ms(), Some(634624));
    assert_eq!(stream.0.url(), URL);
    assert_eq!(streams[0].download.as_deref(), Some(URL));
    assert!(!format!("{streams:?}").contains("expire"));
}

#[test]
fn invalid_sizes_and_mixed_codecs_are_rejected() {
    for size in [json!("0"), json!("bad"), json!(u64::MAX)] {
        let mut item = audio(128000);
        item["contentLength"] = size;
        assert!(parse(&response(vec![item]), ID).is_err());
    }
    let mut item = audio(128000);
    item["mimeType"] = json!(r#"audio/mp4; codecs="ac-3, mp4a.40.2""#);
    assert!(parse(&response(vec![item]), ID).is_err());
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
        assert!(source(&item, &Client::new()).is_none());
    }
    let mut item = audio(128000);
    item["mimeType"] = json!("audio/webm");
    assert!(source(&item, &Client::new()).is_none());
}
