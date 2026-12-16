use super::*;
use crate::plugins::providers::ProviderRegistry;

const SONG: &str = "/masego/you-gon-learn-some-jazz-today-52158";
const CID: &str = "QmUaTD96opHnvX4fXfEEMp32ehsbabxKkKhYGQWvuLkKJV";
const ITEM: &str = r#"{
    "id":"DvpNO","permalink":"/masego/you-gon-learn-some-jazz-today-52158",
    "title":"Jazz","user":{"name":"Masego"},"duration":93,
    "cover_art_sizes":"QmSxdWD8odHUxmnjVYvo85ekCAxxiTpdCM6UDe6VSQvYqc",
    "album_backlink":{"playlist_name":"Loose Thoughts"},
    "is_streamable":true,"is_stream_gated":false,"is_available":true
}"#;

#[test]
fn links_are_stable_across_catalog_metadata_and_share_urls() {
    let mut registry = ProviderRegistry::default();
    registry
        .register(AudiusProvider::new(Client::new()))
        .unwrap();
    let link = format!("https://audius.co{SONG}/?ref=name#time");
    let stub = registry.track_link(&link).unwrap();
    let raw = format!(r#"{{"data":{ITEM}}}"#);
    let track = catalog::metadata(&raw, SONG, "DvpNO").unwrap();
    assert_eq!(stub.id, track.id);
    assert_eq!(track.source_id, SONG);
    assert_eq!(track.artist, "Masego");
    assert_eq!(track.album, "Loose Thoughts");
    assert_eq!(track.duration_ms, 93_000);
    let cover = track.artwork.as_deref().unwrap();
    assert!(registry.artwork_url("audius", cover).is_some());
    assert!(
        registry
            .artwork_url("audius", &format!("{cover}?x=1"))
            .is_none()
    );
    assert!(catalog::metadata(&raw, SONG, "Other").is_err());
    assert!(catalog::metadata(&raw, "/other/song", "DvpNO").is_err());
    let album = "https://audius.co/masego/album/loose-thoughts-5614";
    assert_eq!(
        registry.playlist_link(album),
        Some(("audius", "/masego/album/loose-thoughts-5614".into()))
    );
    for bad in [
        album,
        "https://audius.co.fake/artist/song",
        "https://audius.co/user/track%2Fname",
        "https://audius.co/user/song/more",
        "https://audius.co/user/",
        "https://audius.co/user//",
    ] {
        assert!(registry.track_link(bad).is_err(), "{bad}");
    }
}

#[test]
fn unavailable_tracks_are_never_returned_as_playable() {
    for flag in ["is_delete", "is_unlisted", "is_scheduled_release"] {
        let hidden = format!(r#"{{"data":{{"{flag}":true,{}}}"#, &ITEM[1..]);
        assert!(catalog::metadata(&hidden, SONG, "DvpNO").is_err());
    }
    let gated = ITEM.replace("false", "true");
    let data = format!(r#"{{"data":[{gated},{ITEM}]}}"#);
    let songs = catalog::tracks(&data, 10).unwrap();
    assert_eq!(songs.len(), 1);
    assert_eq!(songs[0].title, "Jazz");
    let disabled = format!(r#"{{"data":{ITEM}}}"#).replace("true", "false");
    assert!(catalog::metadata(&disabled, SONG, "DvpNO").is_err());
    assert!(catalog::tracks(r#"{"data":[{}]}"#, 10).is_err());
    let mixed = format!(r#"{{"data":[null,{{}},{ITEM}]}}"#);
    assert_eq!(catalog::tracks(&mixed, 10).unwrap()[0].source_id, SONG);
}

#[test]
fn collections_require_a_complete_public_listing_with_the_requested_permalink() {
    let path = "/artist/playlist/mix";
    let data = format!(
        r#"{{"data":[{{"permalink":"{path}","is_private":false,"is_delete":false,
        "is_stream_gated":false,"track_count":2,"tracks":[{ITEM},{ITEM}]}}]}}"#
    );
    let tracks = catalog::collection(&data, path).unwrap();
    assert_eq!(tracks.len(), 2);
    assert_eq!(tracks[0].id, tracks[1].id);
    assert!(catalog::collection(&data, "/other/playlist/mix").is_err());
    let partial = data.replace("\"track_count\":2", "\"track_count\":3");
    assert!(catalog::collection(&partial, path).is_err());
    let private = data.replace("\"is_private\":false", "\"is_private\":true");
    assert!(catalog::collection(&private, path).is_err());
}

#[test]
fn cdn_must_match_the_selected_content_and_approved_storage() {
    let node = format!("https://creatornode.audius.co/tracks/cidstream/{CID}?signature=test");
    let cdn = format!(
        "https://{}/kKJ/{CID}?x=1",
        crate::config::network::AUDIUS_CDN
    );
    assert_eq!(stream::content_id(&node), Some(CID));
    assert!(stream::media_url(&cdn, CID).is_ok());
    assert!(stream::media_url(&cdn, "another").is_err());
    assert!(crate::network::public_url(&cdn).is_err());
    for invalid in [
        cdn.replace("validator.", "other."),
        cdn.replace("/kKJ/", "/wrong-dir/"),
        cdn.replace("https:", "http:"),
        cdn.replace(".com/", ".com.example/"),
        cdn.replace("https://", "https://user@"),
    ] {
        assert!(stream::media_url(&invalid, CID).is_err());
    }
    assert!(stream::content_id(&node.replace(".co/", ".co.example/")).is_none());
}

#[tokio::test]
async fn invalid_input_fails_without_network_access() {
    let service = AudiusProvider::new(Client::new());
    assert!(service.metadata("audius:/a/../track".into()).await.is_err());
    assert!(
        service
            .search("https://other.invalid".into(), 0, 10)
            .await
            .is_err()
    );
    assert!(
        service
            .search("song".into(), 200, 10)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(service.playlist("/artist/song".into()).await.is_err());
    assert!(service.sources(Track::default()).await.is_err());
    assert!(service.downloads(Track::default()).await.is_err());
}
