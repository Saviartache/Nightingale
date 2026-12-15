use super::*;
use links::{Link, search_url};
use serde_json::json;

const ID: &str = "1301WleyT98MSxVHPZCA6M";
const ART: &str = "https://i.scdn.co/image/ab67616d00001e0266437708f58fc26c93c6d6e8";

#[test]
fn share_links_preserve_the_entity_type_and_drop_tracking_data() {
    let spotify = SpotifyProvider::new(Client::new());
    for (kind, label) in [
        ("track", "Трек"),
        ("album", "Альбом"),
        ("playlist", "Плейлист"),
    ] {
        let canonical = format!("https://open.spotify.com/{kind}/{ID}");
        for prefix in ["", "intl-pt/", "embed/"] {
            let raw = format!("https://open.spotify.com/{prefix}{kind}/{ID}/?si=discard#fragment");
            let url = Url::parse(&raw).unwrap();
            let track = spotify.track_link(&url).unwrap().unwrap();
            assert_eq!(track.id, format!("spotify:{kind}:{ID}"));
            assert_eq!(track.source_id, format!("{kind}:{ID}"));
            assert!(spotify.badge(&track).name.contains(label));
            let link = Link::from_id(&track.id).unwrap();
            assert_eq!(link.original().as_str(), canonical);
            assert_eq!(link.oembed().query_pairs().next().unwrap().1, canonical);
        }
    }
}

#[test]
fn rejects_ambiguous_or_untrusted_links() {
    for raw in [
        format!("http://open.spotify.com/track/{ID}"),
        format!("https://name@open.spotify.com/track/{ID}"),
        format!("https://open.spotify.com:8443/track/{ID}"),
        format!("https://open.spotify.com.evil.example/track/{ID}"),
        format!("https://open.spotify.com/user/playlist/{ID}"),
        format!("https://open.spotify.com/track/{ID}/more"),
        format!("https://open.spotify.com/track/{ID}_"),
        "https://open.spotify.com/track/short".to_owned(),
    ] {
        assert!(Link::from_url(&Url::parse(&raw).unwrap()).is_none());
    }
}

#[test]
fn metadata_is_a_link_preview_without_audio_or_executable_html() {
    let spotify = SpotifyProvider::new(Client::new());
    let caps = spotify.capabilities();
    assert!(caps.external_link && caps.external_search && caps.metadata);
    assert!(!caps.playback && !caps.download && !caps.search && !caps.playlists);
    let link = Link::from_id("spotify:track:1301WleyT98MSxVHPZCA6M").unwrap();
    let data = json!({
        "provider_name": "Spotify",
        "title": "  Étude  ",
        "iframe_url": format!("https://open.spotify.com/embed/track/{ID}?utm_source=oembed"),
        "html": "<iframe src='https://invalid.example'></iframe>",
        "thumbnail_url": ART,
    });
    let track = preview(link, &data.to_string()).unwrap();
    assert_eq!(track.title, "Étude");
    assert_eq!(track.artwork.as_deref(), Some(ART));
    assert!(track.format.is_empty() && track.local_path.is_none());
    assert_eq!(track.duration_ms, 0);
    for (key, value) in [
        ("provider_name", "Other"),
        (
            "iframe_url",
            "https://open.spotify.com/embed/album/1301WleyT98MSxVHPZCA6M",
        ),
        ("title", "   "),
        ("title", "one\ntwo"),
    ] {
        let mut bad = data.clone();
        bad[key] = value.into();
        assert!(preview(link, &bad.to_string()).is_err());
    }
}

#[test]
fn missing_or_untrusted_artwork_does_not_invalidate_the_title() {
    let link = Link::from_id("playlist:37i9dQZF1DXcBWIGoYBM5M").unwrap();
    for invalid in [
        None,
        Some("file:///private.txt"),
        Some("https://i.scdn.co.invalid/image/abcdef"),
        Some("https://i.scdn.co/image/invalid.jpg?secret=value"),
    ] {
        let data = json!({"title":"Hits", "provider_name":"Spotify", "thumbnail_url":invalid});
        let track = preview(link, &data.to_string()).unwrap();
        assert_eq!(track.title, "Hits");
        assert!(track.artwork.is_none());
    }
}

#[test]
fn external_search_uses_one_encoded_segment_and_rejects_urls() {
    assert_eq!(
        search_url("").unwrap().as_str(),
        "https://open.spotify.com/search"
    );
    let url = search_url(" AC/DC ?#% ").unwrap();
    assert_eq!(url.path(), "/search/AC%2FDC%20%3F%23%25");
    assert!(url.query().is_none() && url.fragment().is_none());
    for query in [
        "..",
        ".",
        "https://example.org/a?secret",
        "a\nb",
        &"x".repeat(1025),
    ] {
        assert!(search_url(query).is_err());
    }
}

#[tokio::test]
async fn invalid_saved_items_fail_before_opening_a_browser_or_requesting_metadata() {
    let spotify = SpotifyProvider::new(Client::new());
    let mut track = Link::from_id("track:1301WleyT98MSxVHPZCA6M")
        .unwrap()
        .track(None);
    track.source_id = format!("album:{ID}");
    assert!(spotify.open_original(track).await.is_err());
    assert!(
        spotify
            .metadata("spotify:track:../other".into())
            .await
            .is_err()
    );
}
