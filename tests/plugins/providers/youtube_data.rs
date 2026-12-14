use super::{Page, Pages, Resource, duration, ordered, playlist_name, track};
use serde_json::{Value, json};

fn video(id: &str) -> Value {
    json!({
        "id":id,
        "snippet":{"title":" song ","channelTitle":"artist","liveBroadcastContent":"none"},
        "contentDetails":{"duration":"PT1H2M3S"}
    })
}

#[test]
fn hydrates_original_order_without_deleted_entries_or_unrelated_videos() {
    let rows = [
        video("abcdefghijk"),
        video("ABCDEFGHIJK"),
        video("12345678901"),
    ];
    let ids = ["ABCDEFGHIJK", "missing-id1", "abcdefghijk", "ABCDEFGHIJK"];
    let tracks = ordered(&ids, &rows);
    assert_eq!(tracks.len(), 3);
    assert_eq!(tracks[0].id, "youtube:ABCDEFGHIJK");
    assert_eq!(tracks[1].source_id, "abcdefghijk");
    assert_eq!(tracks[0], tracks[2]);
    assert_eq!(tracks[0].duration_ms, 3_723_000);
    assert_eq!(tracks[0].title, "song");
    assert_eq!(tracks[0].artist, "artist");
    assert!(!tracks[0].favorite);
}

#[test]
fn rejects_invalid_metadata_and_unsupported_live_videos() {
    assert!(track(&video("bad/id")).is_none());
    let mut item = video("abcdefghijk");
    item["snippet"]["liveBroadcastContent"] = "live".into();
    assert!(track(&item).is_none());
    assert!(playlist_name(&json!({"id":"../x","snippet":{"title":"Playlist"}})).is_none());
    assert_eq!(
        playlist_name(&json!({"id":"PL-123","snippet":{"title":"My list"}})),
        Some(("PL-123".into(), "My list".into()))
    );
}

#[test]
fn duration_handles_days_and_rejects_malformed_or_overflowing_values() {
    for (value, ms) in [("PT5S", 5000), ("PT2M", 120_000), ("P1DT1H", 90_000_000)] {
        assert_eq!(duration(value), Some(ms));
    }
    for bad in ["PT", "PT3", "PT1Sx", "PT1S2M", "PT18446744073709551615H"] {
        assert_eq!(duration(bad), None);
    }
}

#[test]
fn next_page_is_encoded_and_does_not_change_api_origin_or_other_parameters() {
    let mut pages = Pages::new(Resource::Playlists, &[("mine", "true")]);
    let url = pages.url();
    assert_eq!(url.domain(), Some("youtube.googleapis.com"));
    assert!(!url.query_pairs().any(|(key, _)| key == "pageToken"));
    let page = || {
        serde_json::from_value::<Page>(json!({"items":[],"nextPageToken":"a&mine=false"})).unwrap()
    };
    pages.advance(page()).unwrap();
    let next = pages.url();
    assert_eq!(next.domain(), url.domain());
    assert!(
        next.query_pairs()
            .any(|(key, value)| key == "mine" && value == "true")
    );
    assert!(
        next.query_pairs()
            .any(|(key, value)| key == "pageToken" && value == "a&mine=false")
    );
    assert!(pages.advance(page()).is_err());
}
