use super::*;
use serde_json::json;

const ID: &str = "AbC_9-Fxy78";
const BASE: &str = "https://www.youtube.com/api/timedtext?v=AbC_9-Fxy78";

#[test]
fn picks_a_manual_track_with_a_url_for_the_selected_video() {
    let response = json!({"captions":{"playerCaptionsTracklistRenderer":{"captionTracks":[
        {"kind":"asr","languageCode":"ru","baseUrl":format!("{BASE}&kind=asr")},
        {"languageCode":"ru","baseUrl":"https://www.youtube.com.invalid/api/timedtext"},
        {"languageCode":"en","baseUrl":format!("{BASE}&lang=en")},
        {"languageCode":"ru","baseUrl":format!("{BASE}&lang=ru")}
    ]}}});
    assert_eq!(
        select(&response, ID).unwrap().as_str(),
        format!("{BASE}&lang=ru&fmt=json3")
    );
    assert!(select(&response, "AbC_9-Fxy77").is_none());
    let automatic = json!({"captions":{"playerCaptionsTracklistRenderer":{"captionTracks":[
        {"kind":"asr","languageCode":"en","baseUrl":format!("{BASE}&fmt=json3")}
    ]}}});
    assert_eq!(
        select(&automatic, ID).unwrap().as_str(),
        format!("{BASE}&fmt=json3")
    );
}

#[test]
fn rejects_unknown_paths_mixed_origins_and_ambiguous_parameters() {
    for url in [
        "http://www.youtube.com/api/timedtext?v=AbC_9-Fxy78",
        "https://www.youtube.com/api/other?v=AbC_9-Fxy78",
        "https://name@www.youtube.com/api/timedtext?v=AbC_9-Fxy78",
        "https://www.youtube.com:8443/api/timedtext?v=AbC_9-Fxy78",
        "https://www.youtube.com.invalid/api/timedtext?v=AbC_9-Fxy78",
        "https://www.youtube.com/api/timedtext",
        "https://www.youtube.com/api/timedtext?v=AbC_9-Fxy78#foo",
        "https://www.youtube.com/api/timedtext?v=AbC_9-Fxy78&v=123",
        "https://www.youtube.com/api/timedtext?v=AbC_9-Fxy78&fmt=unknown",
    ] {
        assert!(address(url, ID).is_none());
    }
}

#[test]
fn joins_segments_sorts_lines_and_skips_timing_events() {
    let lines = parse(
        r#"{"events":[
            {"tStartMs":900,"segs":[{"utf8":"last"}]},
            {"tStartMs":300},
            {"tStartMs":400,"segs":[{"utf8":"\n"}]},
            {"tStartMs":10,"segs":[{"utf8":"two"},{"utf8":" words"}]}
        ]}"#,
    )
    .unwrap();
    assert_eq!(lines, vec![(10, "two words".into()), (900, "last".into())]);
    assert!(parse("invalid").is_err());
    assert!(parse("{}").is_err());
}
