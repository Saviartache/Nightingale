use super::{Client, PlaybackSource, Window, abr::State, source, ump::Segment};
use serde_json::{Value, json};

#[path = "sabr/fragmented.rs"]
mod fragmented;

const URL: &str = "https://rr1.googlevideo.com/videoplayback?itag=140&expire=1234";

fn response() -> Value {
    json!({
        "videoDetails": {"videoId": "abcdefghijk"},
        "streamingData": {
            "serverAbrStreamingUrl": URL,
            "adaptiveFormats": [{
                "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"",
                "itag": 140,
                "averageBitrate": 128001,
                "contentLength": "500",
                "lastModified": "684653798",
                "approxDurationMs": "32500"
            }]
        },
        "responseContext": {
            "serviceTrackingParams": [{"params":[{"key":"cver","value":"1.0"}]}]
        },
        "playerConfig": {"mediaCommonConfig": {
            "mediaUstreamerRequestConfig": {"videoPlaybackUstreamerConfig":"AQI="}
        }}
    })
}

#[tokio::test]
async fn public_sabr_metadata_yields_one_bounded_opaque_stream() {
    let audio = source(Client::new(), &response()).unwrap();
    assert_eq!(audio.download.as_deref(), Some(URL));
    assert_eq!(audio.quality, "128 кбит/с");
    assert_eq!(audio.format, "m4a");
    assert!(!format!("{audio:?}").contains("expire"));
    let PlaybackSource::Segments(stream) = audio.playback else {
        panic!("expected segmented media");
    };
    assert_eq!(stream.0.size(), 500);
    assert_eq!(stream.0.provider(), "youtube");
    assert_eq!(stream.0.url(), URL);
    assert!(stream.0.chunk(500).await.is_err());
}

#[test]
fn malformed_or_protected_formats_cannot_create_a_stream() {
    for (field, value) in [
        ("drmTrackType", json!("protected")),
        ("signatureCipher", json!("protected")),
        ("audioTrack", json!({"audioIsDefault": false})),
        ("itag", json!(251)),
        ("contentLength", json!("0")),
        ("approxDurationMs", json!("invalid")),
    ] {
        let mut data = response();
        data["streamingData"]["adaptiveFormats"][0][field] = value;
        assert!(source(Client::new(), &data).is_err());
    }
    for field in ["responseContext", "playerConfig"] {
        let mut data = response();
        data[field] = Value::Null;
        assert!(source(Client::new(), &data).is_err());
    }
}

fn init() -> Segment {
    Segment {
        init: true,
        bytes: vec![0; 8],
        ..Default::default()
    }
}

fn media(sequence: u64, offset: Option<u64>) -> Segment {
    Segment {
        sequence,
        bytes: vec![sequence as u8; 4],
        offset,
        start_ms: Some((sequence - 1) * 1000),
        duration_ms: Some(1000),
        ..Default::default()
    }
}

#[test]
fn streaming_keeps_the_header_and_only_the_latest_contiguous_media() {
    let mut window = Window::default();
    assert!(matches!(window.request(0, 24, 4000), (0, State::Initial)));
    window.replace(vec![init()], 24).unwrap();
    let first = window.get(0, 24).unwrap();
    assert!(matches!(
        window.request(8, 24, 4000),
        (0, State::Initialized)
    ));
    window
        .replace(vec![media(2, None), media(1, None)], 24)
        .unwrap();
    assert_eq!(window.get(12, 24).unwrap().data.as_ref(), &[2; 4]);
    let (2000, State::Buffered(range)) = window.request(16, 24, 4000) else {
        panic!("missing continuation");
    };
    assert_eq!((range.first_segment, range.last_segment), (1, 2));
    window.replace(vec![media(3, None)], 24).unwrap();
    assert_eq!(window.get(17, 24).unwrap().offset, 16);
    assert!(window.get(12, 24).is_none());
    assert!(std::sync::Arc::ptr_eq(
        &first.data,
        &window.get(0, 24).unwrap().data
    ));
}

#[test]
fn seeks_require_a_known_byte_offset_and_invalid_batches_do_not_evict_good_data() {
    let mut window = Window::default();
    window.replace(vec![init(), media(1, None)], 24).unwrap();
    assert!(matches!(
        window.request(20, 24, 4000),
        (3000, State::Initialized)
    ));
    for parts in [
        vec![media(4, None)],
        vec![media(4, Some(21))],
        vec![media(2, Some(11))],
        vec![media(2, None), media(4, Some(20))],
        vec![media(2, None), media(2, None)],
        vec![],
    ] {
        assert!(window.replace(parts, 24).is_err());
        assert_eq!(window.get(8, 24).unwrap().data.as_ref(), &[1; 4]);
    }
    window.replace(vec![media(4, Some(20))], 24).unwrap();
    assert_eq!(window.get(23, 24).unwrap().offset, 20);
    assert!(window.get(24, 24).is_none());
    assert!(matches!(
        window.request(13, 24, 4000),
        (1250, State::Initialized)
    ));
}
