use super::*;
use crate::plugins::providers::services::tests::provider;
use serde_json::json;

#[test]
fn ringtone_samples_cannot_be_used_as_full_recordings() {
    let p = provider(&SITE);
    let row = json!({
        "perma_url":"https://www.jiosaavn.com/song/song-name/abcdef1234",
        "song":"A &amp; B", "primary_artists":"Artist",
        "duration":"315", "vlink":"https://jt.saavncdn.com/js/12345678.mp3"
    });
    let result = song(&p, &row).unwrap();
    assert_eq!(result.track.title, "A & B");
    assert_eq!(result.track.duration_ms, 315000);
    assert!(result.audio.is_none());
}
