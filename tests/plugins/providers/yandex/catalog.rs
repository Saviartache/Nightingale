use super::*;
use serde_json::json;

const UUID: &str = "ge.d7aed00b-5de3-4973-873d-a950bd03e0fb";

fn song(id: u64) -> Value {
    json!({
        "id": id, "title": " Облака ", "version": "Live", "available": true,
        "artists": [{"name": "Анна"}, {"name": "Пётр"}], "durationMs": 212_100,
        "albums": [{
            "title": "Небо",
            "coverUri": "avatars.yandex.net/get-music-content/123/abc.a.456-1/%%"
        }]
    })
}

#[test]
fn discovery_preserves_relevance_for_matching_and_missing_years() {
    let mut rows = [song(1), song(2), song(3), song(4), song(5)];
    rows[1]["albums"][0]["year"] = 2024.into();
    rows[2]["albums"][0]["year"] = 2026.into();
    rows[3]["albums"][0]["year"] = 99999.into();
    rows[4]["albums"][0]["year"] = 2026.into();
    let tracks = release::newest_first(rows.iter().filter_map(dated_track).collect());
    let ids: Vec<_> = tracks.iter().map(|t| t.source_id.as_str()).collect();
    assert_eq!(ids, ["3", "5", "2", "1", "4"]);
}

#[test]
fn metadata_accepts_numeric_or_string_ids_and_keeps_stable_identity() {
    let mut entry = song(42);
    let track = metadata_track(&json!([entry]), "42").unwrap();
    assert_eq!(track.id, "yandex:42");
    assert_eq!(track.provider, "yandex");
    assert_eq!(track.source_id, "42");
    assert_eq!(track.title, "Облака (Live)");
    assert_eq!(track.artist, "Анна, Пётр");
    assert_eq!(track.album, "Небо");
    assert_eq!(track.duration_ms, 212_100);
    assert_eq!(
        track.artwork.as_deref(),
        Some("https://avatars.yandex.net/get-music-content/123/abc.a.456-1/400x400")
    );
    entry["id"] = "42".into();
    assert_eq!(metadata_track(&json!([entry]), "42").unwrap(), track);
    assert!(metadata_track(&json!([entry]), "43").is_err());
    assert!(metadata_track(&json!([]), "42").is_err());
    assert!(metadata_track(&json!([entry, entry]), "42").is_err());
}

#[test]
fn rejects_invalid_tracks_and_never_uses_untrusted_artwork() {
    let mut row = song(3);
    row["coverUri"] = "avatars.yandex.net.invalid/get-music-content/123/abc/%%".into();
    row["durationMs"] = u64::MAX.into();
    let track = track::parse(&row).unwrap();
    assert!(track.artwork.is_none());
    assert_eq!(track.duration_ms, 0);
    for (field, invalid) in [
        ("id", json!("../3")),
        ("id", json!(-1)),
        ("title", json!("\u{0000}broken")),
        ("title", json!(" ")),
        ("available", json!(false)),
    ] {
        let mut bad = row.clone();
        bad[field] = invalid;
        assert!(track::parse(&bad).is_none());
    }
}

#[test]
fn search_slices_pages_before_filtering_and_distinguishes_empty_from_broken_data() {
    let page = json!({
        "type": "track", "page": 1, "perPage": 3, "tracks": {"results": [song(1), song(2), song(3)]}
    });
    let tracks = search_page(&page, "track", 1, 3, 1..3).unwrap();
    assert_eq!(tracks.len(), 2);
    assert_eq!(tracks[0]["id"], 2);
    assert_eq!(tracks[1]["id"], 3);
    let empty = json!({"page": 0, "perPage": 3, "type": "track"});
    assert!(search_page(&empty, "track", 0, 3, 0..3).unwrap().is_empty());
    assert!(search_page(&page, "track", 0, 3, 0..3).is_err());
    assert!(search_page(&page, "track", 1, 1, 0..1).is_err());
    assert!(search_page(&page, "artist", 1, 3, 0..1).is_err());
    assert!(search_page(&Value::Null, "track", 0, 3, 0..3).is_err());
}

#[test]
fn artist_and_album_pages_use_only_the_requested_group_and_allow_a_short_last_page() {
    let mut page = json!({
        "page": 2, "perPage": 10, "type": "artist",
        "artists": {"results": [{"id": 101}]},
        "albums": {"results": [{"id": 102}]}
    });
    let artists = search_page(&page, "artist", 2, 10, 0..10).unwrap();
    assert_eq!(artists, [json!({"id": 101})]);
    page["type"] = "album".into();
    let albums = search_page(&page, "album", 2, 10, 0..10).unwrap();
    assert_eq!(albums, [json!({"id": 102})]);
    assert!(
        search_page(&page, "album", 2, 10, 5..10)
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn invalid_requests_and_bounds_stop_before_network_io() {
    let api = Api::new(crate::network::client().unwrap());
    for (query, offset, limit) in [("", 0, 10), ("a", 0, 0), ("a", 200, usize::MAX)] {
        assert!(search(&api, query, offset, limit).await.unwrap().is_empty());
    }
    for query in [
        "https://example.org/song?key=private",
        "a\0b",
        &"x".repeat(1025),
    ] {
        assert_eq!(
            search(&api, query, 0, 10).await.unwrap_err(),
            "Недопустимый поисковый запрос"
        );
    }
    for id in ["../other", "0", "yandex:../track"] {
        assert_eq!(
            metadata(&api, id).await.unwrap_err(),
            "Неверный идентификатор трека Яндекс Музыки"
        );
    }
    for id in ["../1000", "user/1/2", "user/1000?other", "not-a-uuid"] {
        assert_eq!(
            playlist(&api, id).await.unwrap_err(),
            "Неверный идентификатор плейлиста Яндекс Музыки"
        );
    }
}

#[test]
fn playlists_and_chart_preserve_order_and_repeats_and_skip_unavailable_tracks() {
    let list = json!({
        "playlistUuid": UUID, "kind": 1000, "uid": 99, "owner": {"login": "yamusic-top"},
        "trackCount": 4,
        "tracks": [
            {"track": song(2)}, {"track": {"id": 3, "available": false}},
            {"track": song(1)}, {"track": song(2)}
        ]
    });
    for id in [Some(UUID), Some("yamusic-top/1000"), Some("99/1000"), None] {
        let tracks = collection(&list, id).unwrap();
        assert_eq!(tracks.len(), 3);
        assert_eq!(tracks[0].source_id, "2");
        assert_eq!(tracks[1].source_id, "1");
        assert_eq!(tracks[2], tracks[0]);
    }
    assert!(collection(&list, Some("99/999")).is_err());
    assert!(collection(&list, Some("another/1000")).is_err());
}

#[test]
fn rejects_incomplete_and_oversized_playlists() {
    for value in [
        json!({"tracks": [{"id": 45}], "trackCount": 1}),
        json!({"tracks": [{"track": song(1)}], "trackCount": 2}),
        json!({"tracks": [{"track": song(1)}], "trackCount": 501}),
        json!({"tracks": [], "trackCount": 0}),
        Value::Null,
    ] {
        assert!(collection(&value, None).is_err());
    }
}
