use super::*;
use serde_json::json;

const TRACK: &str = "1301WleyT98MSxVHPZCA6M";
const OTHER: &str = "4uLU6hMCjMI75M1A2tKUQC";
const ALBUM: &str = "2up3OPMp9Tb4dAKM2erWXQ";
const ARTIST: &str = "0TnOYISbd1XYRBk9myaseg";
const COVER: &str = "https://i.scdn.co/image/ab67616d00001e02ff9ca10b55ce82ae553c8228";

fn album() -> Value {
    json!({
        "type": "album", "id": ALBUM, "name": "Полёт", "release_date": "2021-10-12",
        "artists": [{"name": "Луна"}], "images": [{"url": COVER}]
    })
}

fn song(id: &str) -> Value {
    json!({
        "type": "track", "id": id, "name": "  Дорога  ", "duration_ms": 215_100,
        "artists": [{"name": "Луна"}, {"name": "Марс"}],
        "album": album(), "is_playable": true, "is_local": false
    })
}

#[test]
fn discovery_prefers_newer_releases_and_accepts_partial_dates() {
    let mut newer = song(OTHER);
    newer["album"]["release_date"] = "2021-10-13".into();
    let rows = [song(TRACK), newer.clone()];
    let tracks = release::newest_first(rows.iter().filter_map(dated_track).collect());
    assert_eq!(tracks[0].source_id, format!("track:{OTHER}"));
    assert_eq!(tracks[1].source_id, format!("track:{TRACK}"));
    for (date, expected) in [
        ("2023", Some((2023, 0, 0))),
        ("2024-12", Some((2024, 12, 0))),
        ("unknown", None),
    ] {
        newer["album"]["release_date"] = date.into();
        assert_eq!(dated_track(&newer).unwrap().0, expected);
    }
    newer["is_playable"] = false.into();
    assert!(dated_track(&newer).is_none());
}

#[test]
fn metadata_preserves_existing_spotify_ids_and_multiple_artists() {
    let response = song(TRACK);
    let track = metadata_track(&response, TRACK).unwrap();
    assert_eq!(track.provider, "spotify");
    assert_eq!(track.id, format!("spotify:track:{TRACK}"));
    assert_eq!(track.source_id, format!("track:{TRACK}"));
    assert_eq!(track.title, "Дорога");
    assert_eq!(track.artist, "Луна, Марс");
    assert_eq!(track.album, "Полёт");
    assert_eq!(track.duration_ms, 215_100);
    assert_eq!(track.artwork.as_deref(), Some(COVER));
    assert!(metadata_track(&response, OTHER).is_err());
}

#[test]
fn invalid_or_restricted_tracks_are_not_playable_and_covers_are_validated() {
    for (field, bad) in [
        ("type", json!("episode")),
        ("id", json!("../bad")),
        ("name", json!("a\nb")),
        ("duration_ms", json!(u64::MAX)),
        ("is_local", json!(true)),
        ("is_playable", json!(false)),
        ("restrictions", json!({"reason":"product"})),
    ] {
        let mut row = song(TRACK);
        row[field] = bad;
        assert!(data::track(&row).is_none());
    }
    let mut row = song(TRACK);
    row["album"]["images"][0]["url"] = "https://example.org/cover".into();
    assert!(data::track(&row).unwrap().artwork.is_none());
}

#[test]
fn catalog_results_distinguish_artist_and_album_and_validate_identity() {
    let artist = json!({"type": "artist", "id": ARTIST, "name": "Луна"});
    let item = data::artist(&artist).unwrap();
    assert_eq!(item.title, "Луна");
    assert_eq!(item.kind, CatalogKind::Artist);
    assert!(data::artist(&album()).is_none());
    assert!(data::album(&artist).is_none());
    let release = data::album(&album()).unwrap();
    assert_eq!(release.kind, CatalogKind::Album);
    assert_eq!(release.id, ALBUM);
    assert_eq!(release.subtitle, "Луна · 2021");
    assert_eq!(release.year, Some(2021));
    let mut bad = album();
    bad["id"] = "../bad".into();
    assert!(data::album(&bad).is_none());
}

#[test]
fn album_rows_inherit_cover_and_title_without_accepting_other_albums() {
    let row = song(TRACK);
    let mut simplified = row.clone();
    simplified["album"] = Value::Null;
    assert_eq!(data::album_track(&simplified, &album()), data::track(&row));
    let mut foreign = album();
    foreign["id"] = OTHER.into();
    assert!(data::album_track(&row, &foreign).is_none());
}

#[test]
fn search_does_not_send_links_or_oversized_queries_to_spotify() {
    for query in [
        "https://example.com/song?private",
        "open.spotify.com/track/1301WleyT98MSxVHPZCA6M?si=private",
        "track example.com?key=private",
        "foo spotify:track:abc",
        "spotify:track:abc",
        "A\nB",
        &"я".repeat(251),
    ] {
        assert!(validate_query(query).is_err());
    }
    assert!(validate_query(&"я".repeat(250)).is_ok());
    assert!(validate_query("AC/DC").is_ok());
}

#[tokio::test]
async fn invalid_ids_and_empty_search_windows_stop_before_authentication() {
    let api = Api::new(crate::network::client().unwrap());
    for (offset, limit) in [(0, 0), (200, 1), (usize::MAX, usize::MAX)] {
        let tracks = search(&api, "Луна", offset, limit).await.unwrap();
        assert!(tracks.is_empty());
    }
    for id in ["../other", "spotify:album:2up3OPMp9Tb4dAKM2erWXQ"] {
        assert_eq!(
            metadata(&api, id).await.unwrap_err(),
            "Неверный идентификатор трека Spotify"
        );
        assert_eq!(
            playlist(&api, id).await.unwrap_err(),
            "Неверный идентификатор плейлиста Spotify"
        );
        let item = CatalogItem {
            kind: CatalogKind::Artist,
            id: id.into(),
            title: String::new(),
            subtitle: String::new(),
            year: None,
        };
        assert_eq!(
            browse(&api, item).await.unwrap_err(),
            "Неверный идентификатор каталога Spotify"
        );
    }
}

#[test]
fn pages_validate_the_requested_window_without_trusting_next_urls() {
    let page = json!({
        "items": [song(TRACK)], "offset": 10, "limit": 10, "total": 11,
        "next": "https://example.org/never-follow"
    });
    assert_eq!(items(&page, 10, 10).unwrap().len(), 1);
    assert!(items(&page, 0, 10).is_err());
    assert!(items(&page, 10, 1).is_err());
    assert!(items(&Value::Null, 0, 10).is_err());
    let empty = json!({"items": [], "offset": 0, "limit": 10, "total": 0});
    assert!(items(&empty, 0, 10).unwrap().is_empty());
}

#[test]
fn playlists_read_new_and_legacy_rows_preserving_order_and_repeats() {
    let rows = json!([
        {"item": song(TRACK)},
        {"item": null, "track": song(OTHER)},
        {"item": {"type": "episode"}},
        {"item": song(OTHER), "is_local": true},
        {"item": {"type": "track", "is_playable": false}},
        {"track": song(OTHER)},
        {"item": song(TRACK)}
    ]);
    let result: Vec<_> = rows
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|row| lists::playlist_track(row).unwrap())
        .collect();
    assert_eq!(result.len(), 3);
    assert_eq!(result[0].id, format!("spotify:track:{TRACK}"));
    assert_eq!(result[1].id, format!("spotify:track:{OTHER}"));
    assert_eq!(result[0], result[2]);
    assert!(lists::playlist_track(&json!({"item": {"type":"track"}})).is_err());
    assert!(lists::playlist_track(&json!({})).is_err());
}

#[test]
fn incomplete_oversized_and_changing_collections_are_rejected() {
    let mut page = json!({"limit": 2, "offset": 0, "total": 3, "items": [1, 2]});
    assert_eq!(lists::rows(&page, 0, 2, 3).unwrap().len(), 2);
    assert!(lists::rows(&page, 0, 2, 4).is_err());
    page["items"] = json!([1]);
    assert!(lists::rows(&page, 0, 2, 3).is_err());
    page["offset"] = 2.into();
    assert_eq!(lists::rows(&page, 2, 2, 3).unwrap().len(), 1);
    page["total"] = 501.into();
    assert!(lists::total(&page).is_err());
}
