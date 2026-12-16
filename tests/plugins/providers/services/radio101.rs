use super::*;
use serde_json::json;

#[test]
fn live_stations_use_the_best_valid_mirror_and_never_accept_track_clips() {
    let track = SITE.track("radio/channel/160".into());
    let row = |id: u16, rate: u16| {
        json!({
            "titleChannel":"Rock", "format":"AAC", "quality":rate,
            "urlStream":format!("https://pub0101.101.ru/stream/pro/aac/{rate}/{id}?token=abcdefghijklmnop")
        })
    };
    let data = json!({"result":[row(161, 320), row(160, 32), row(160, 64)]});
    let details = station(track.clone(), &data).unwrap();
    assert_eq!(details.track.bitrate_kbps(), Some(64));
    assert_eq!(details.track.duration_ms, 0);
    assert_eq!(details.track.source_id, "radio/channel/160");
    assert_eq!(details.audio.unwrap().path(), "/stream/pro/aac/64/160");
    assert!(station(track, &json!({"result":[row(161, 128)]})).is_err());
    let sample = Url::parse("https://101.ru/tracklist/track/123").unwrap();
    assert!(SITE.key(&sample).is_none());
}
