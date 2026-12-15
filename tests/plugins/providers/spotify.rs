use super::*;
use crate::plugins::providers::ProviderRegistry;

const ID: &str = "1301WleyT98MSxVHPZCA6M";
const ART: &str = "https://i.scdn.co/image/ab67616d00001e0266437708f58fc26c93c6d6e8";

#[test]
fn share_links_preserve_the_entity_type_and_drop_tracking_data() {
    let spotify = SpotifyProvider::new(Client::new());
    for kind in ["track", "album", "artist", "playlist"] {
        let canonical = format!("https://open.spotify.com/{kind}/{ID}");
        for prefix in ["", "intl-pt/", "embed/"] {
            let raw = format!("https://open.spotify.com/{prefix}{kind}/{ID}/?si=discard#fragment");
            let url = Url::parse(&raw).unwrap();
            let link = Link::from_url(&url).unwrap();
            assert_eq!(link.original().as_str(), canonical);
            if kind == "track" {
                let track = spotify.track_link(&url).unwrap().unwrap();
                assert_eq!(track.id, format!("spotify:track:{ID}"));
                assert_eq!(track.source_id, format!("track:{ID}"));
                assert!(spotify.badge(&track).name.contains("Трек"));
            } else {
                assert!(spotify.track_link(&url).unwrap().is_none());
                if kind == "playlist" {
                    assert_eq!(spotify.playlist_link(&url).as_deref(), Some(ID));
                } else {
                    let item = spotify.catalog_link(&url).unwrap();
                    assert_eq!(item.id, ID);
                    assert_eq!(item.kind == CatalogKind::Artist, kind == "artist");
                }
            }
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
fn accepts_only_public_spotify_artwork() {
    assert!(artwork(&Url::parse(ART).unwrap()));
    for invalid in [
        "file:///private.txt",
        "https://i.scdn.co.invalid/image/abcdef",
        "https://i.scdn.co/image/invalid.jpg?secret=value",
        &format!("{ART}?extra=123"),
    ] {
        assert!(!artwork(&Url::parse(invalid).unwrap()));
    }
}

#[tokio::test]
async fn login_gates_search_and_native_playback_and_logout_revokes_pending_sources() {
    let (spotify, confirm) = SpotifyProvider::with_test_login();
    let mut registry = ProviderRegistry::default();
    registry.register(spotify).unwrap();
    let spotify = registry.registered_remote().next().unwrap();
    let account = spotify.account().unwrap();
    assert!(account.browser_sign_in());
    assert!(!account.signed_in());
    assert_eq!(registry.services().count(), 0);
    for kind in ["track", "album", "artist", "playlist"] {
        let raw = format!("https://open.spotify.com/{kind}/{ID}");
        assert!(registry.track_link(&raw).unwrap_err().contains("Войдите"));
    }
    assert!(spotify.search("test".into(), 0, 10).await.is_err());
    confirm();
    assert_eq!(registry.services().count(), 1);
    let caps = registry.get("spotify").unwrap().capabilities();
    assert!(caps.playback && caps.search && caps.artists && caps.albums && caps.playlists);
    assert!(caps.metadata && caps.recommendations && !caps.download);
    let track = registry
        .track_link(&format!("https://open.spotify.com/track/{ID}"))
        .unwrap();
    let PlaybackSource::Pcm(data) = registry.resolve(track.clone(), false).await.unwrap() else {
        panic!("expected Spotify PCM");
    };
    assert_eq!(data.0.provider(), "spotify");
    account.sign_out();
    assert!(data.0.start(0).is_err());
    assert!(registry.resolve(track, false).await.is_err());
    assert!(registry.services().next().is_none());
}

#[tokio::test]
async fn invalid_saved_items_fail_before_opening_a_browser_or_requesting_metadata() {
    let spotify = SpotifyProvider::new(Client::new());
    let mut track = Link::from_id("track:1301WleyT98MSxVHPZCA6M")
        .unwrap()
        .track()
        .unwrap();
    track.source_id = format!("album:{ID}");
    assert!(spotify.open_original(track.clone()).await.is_err());
    track.id = format!("spotify:album:{ID}");
    assert!(spotify.play(track).await.unwrap_err().contains("выберите"));
    assert!(
        spotify
            .metadata("spotify:track:../other".into())
            .await
            .is_err()
    );
}
