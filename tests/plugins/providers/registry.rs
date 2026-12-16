use crate::core::{PlaybackSource, Track};
use crate::database::Database;
use crate::plugins::providers::{
    Call, DirectProvider, MusicProvider, ProviderCapabilities, ProviderRegistry, builtins,
};
use crate::storage::Storage;
use reqwest::Url;

struct TestService;

impl MusicProvider for TestService {
    fn id(&self) -> &'static str {
        "test-service"
    }

    fn name(&self) -> &'static str {
        "Test Service"
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            recommendations: true,
            playlists: true,
            playback: true,
            ..Default::default()
        }
    }

    fn track_link(&self, url: &Url) -> Result<Option<Track>, String> {
        let matches = url.domain() == Some("catalog.example") && url.path() == "/song.mp3";
        Ok(matches.then(|| Track {
            provider: self.id().into(),
            source_id: "song".into(),
            id: "test-service:song".into(),
            ..Track::default()
        }))
    }

    fn playlist_link(&self, url: &Url) -> Option<String> {
        (url.domain() == Some("catalog.example") && url.path() == "/hits").then(|| "hits".into())
    }

    fn recommendations(&self) -> Call<'_, Vec<Track>> {
        self.playlist("hits".into())
    }

    fn play(&self, track: Track) -> Call<'_, PlaybackSource> {
        Box::pin(async move {
            if track.source_id == "sample" {
                return Ok(PlaybackSource::Preview(
                    self.id(),
                    "https://files.example/clip.mp3".into(),
                ));
            }
            Ok(PlaybackSource::Direct(
                "other-service",
                "https://files.example/song.mp3".into(),
            ))
        })
    }

    fn playlist(&self, id: String) -> Call<'_, Vec<Track>> {
        Box::pin(async move {
            assert_eq!(id, "hits");
            let url = Url::parse("https://catalog.example/song.mp3").unwrap();
            Ok(vec![self.track_link(&url)?.unwrap()])
        })
    }
}

#[tokio::test]
async fn samples_are_never_resolved_as_music_even_if_the_provider_returns_one() {
    let mut registry = ProviderRegistry::default();
    registry.register(TestService).unwrap();
    let track = Track {
        provider: TestService.id().into(),
        source_id: "sample".into(),
        id: "test-service:sample".into(),
        ..Track::default()
    };
    assert!(registry.resolve(track, false).await.is_err());
}

#[test]
fn new_services_get_a_badge_without_catalog_changes() {
    let mut registry = ProviderRegistry::default();
    registry.register(TestService).unwrap();
    let track = registry
        .track_link("https://catalog.example/song.mp3")
        .unwrap();
    let badge = registry.badge(&track);
    assert_eq!(badge.label, TestService.name());
    assert_eq!(badge.name, TestService.name());
    assert_eq!(badge.icon, TestService.icon());
    assert!(badge.accent.is_none());
}

#[test]
fn saved_tracks_keep_their_source_when_services_are_disabled() {
    let mut registry = ProviderRegistry::default();
    registry.register(DirectProvider).unwrap();
    let track = DirectProvider::track("https://example.org/song.flac").unwrap();
    let badge = registry.badge(&track);
    assert_eq!(badge.label, "HTTPS");
    assert_eq!(badge.name, DirectProvider.name());
    assert!(badge.icon.is_some() && badge.accent.is_some());
    registry.apply_disabled(&["direct".into()].into());
    assert!(registry.find("direct").is_none());
    assert_eq!(registry.badge(&track), badge);
}

#[test]
fn local_badges_follow_the_track_format_and_handle_missing_metadata() {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let db = Database::open(&storage).unwrap();
    let registry = builtins(db, reqwest::Client::new()).unwrap();
    let mut track = Track {
        provider: registry.local().unwrap().id().into(),
        ..Track::default()
    };
    for (format, label) in [
        ("flac", "FLAC"),
        ("mp3", "MP3"),
        ("", "Файл"),
        ("a\nb", "Файл"),
    ] {
        track.format = format.into();
        let badge = registry.badge(&track);
        assert_eq!(badge.label, label);
        assert_eq!(badge.name, registry.local().unwrap().name());
    }
    track.provider = "missing".into();
    assert!(!registry.badge(&track).label.trim().is_empty());
}

#[cfg(feature = "youtube")]
#[test]
fn youtube_badge_keeps_brand_case_and_does_not_depend_on_the_codec() {
    let registry = super::youtube_registry();
    let track = registry.track_link(super::WEB).unwrap();
    let badge = registry.badge(&track);
    assert_eq!(badge.label, "YouTube");
    assert_eq!(badge.name, "YouTube Music");
    assert_eq!(badge.icon, registry.get("youtube").unwrap().icon());
    assert!(badge.accent.is_some());
    let mut copy = track.clone();
    copy.format = "m4a".into();
    copy.local_path = Some("music/song.m4a".into());
    assert_eq!(registry.badge(&copy), badge);
}

#[test]
fn service_navigation_and_link_handling_follow_the_build_features() {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let db = Database::open(&storage).unwrap();
    let registry = builtins(db, reqwest::Client::new()).unwrap();
    assert!(registry.local().is_ok());
    assert!(registry.get("direct").is_ok());
    let public = [
        ("hitmo", cfg!(feature = "hitmo")),
        ("soundcloud", cfg!(feature = "soundcloud")),
        ("youtube", cfg!(feature = "youtube")),
        ("zaycev", cfg!(feature = "zaycev")),
    ];
    let subscriptions = [
        ("spotify", cfg!(feature = "spotify")),
        ("yandex", cfg!(feature = "yandex")),
    ];
    let count = public
        .iter()
        .chain(&subscriptions)
        .filter(|(_, included)| *included)
        .count();
    assert_eq!(registry.registered_remote().count(), count + 1);
    for service in registry.registered_remote() {
        let caps = service.capabilities();
        assert!(caps.playback, "{}", service.id());
        assert!(caps.file_links || caps.search, "{}", service.id());
    }
    for (id, enabled) in public {
        assert_eq!(registry.find(id).is_some(), enabled, "{id}");
        assert_eq!(registry.services().any(|p| p.id() == id), enabled, "{id}");
    }
    for (id, included) in subscriptions {
        let service = registry.registered_remote().find(|p| p.id() == id);
        assert_eq!(service.is_some(), included, "{id}");
        if let Some(service) = service {
            assert!(service.description().starts_with("По подписке"), "{id}");
            assert!(!service.account().unwrap().signed_in());
            assert!(registry.find(id).is_none());
            assert!(registry.services().all(|p| p.id() != id));
        }
    }
    let youtube = cfg!(feature = "youtube");
    let video = "https://music.youtube.com/watch?v=AbC_9-Fxy78";
    let playlist = "https://www.youtube.com/playlist?list=PLabc";
    assert_eq!(registry.track_link(video).is_ok(), youtube);
    assert_eq!(registry.playlist_link(playlist).is_some(), youtube);
    assert_eq!(registry.services().any(|p| p.id() == "youtube"), youtube);
}

#[tokio::test]
async fn disabled_services_are_blocked_for_all_workers_but_local_copies_still_play() {
    let mut registry = ProviderRegistry::default();
    registry.register(TestService).unwrap();
    registry.register(DirectProvider).unwrap();
    let worker = registry.clone();
    let mut file = registry
        .track_link("https://files.example/song.mp3")
        .unwrap();
    registry.apply_disabled(&["direct".into(), "test-service".into()].into());
    assert!(worker.services().next().is_none());
    assert!(worker.remote().next().is_none());
    assert_eq!(worker.registered_remote().count(), 2);
    assert!(
        worker
            .playlist_link("https://catalog.example/hits")
            .is_none()
    );
    assert!(worker.track_link("https://files.example/song.mp3").is_err());
    assert!(!worker.can_stream(&file));
    assert!(worker.resolve(file.clone(), false).await.is_err());
    file.local_path = Some("music/song.mp3".into());
    assert!(matches!(
        worker.resolve(file.clone(), false).await.unwrap(),
        PlaybackSource::Local(path) if path == "music/song.mp3"
    ));
    assert!(worker.resolve(file.clone(), true).await.is_err());
    registry.apply_disabled(&Default::default());
    assert!(worker.can_stream(&file));
    assert_eq!(worker.services().count(), 1);
}

#[tokio::test]
async fn providers_cannot_apply_another_services_stream_policy() {
    let mut registry = ProviderRegistry::default();
    registry.register(TestService).unwrap();
    let track = registry
        .track_link("https://catalog.example/song.mp3")
        .unwrap();
    assert!(registry.resolve(track, false).await.is_err());
}

#[tokio::test]
async fn registration_adds_catalog_and_link_routes_before_generic_files() {
    let mut registry = ProviderRegistry::default();
    registry.register(DirectProvider).unwrap();
    let before = registry.clone();
    registry.register(TestService).unwrap();
    let track = registry
        .track_link("https://catalog.example/song.mp3")
        .unwrap();
    assert_eq!(track.provider, "test-service");
    let services: Vec<_> = registry.services().collect();
    assert_eq!(services.len(), 1);
    assert_eq!(services[0].name(), "Test Service");
    let entries = services[0].recommendations().await.unwrap();
    assert_eq!(entries, [track]);
    let hits = "https://catalog.example/hits";
    let (provider, id) = registry.playlist_link(hits).unwrap();
    let playlist = registry.get(provider).unwrap().playlist(id).await.unwrap();
    assert_eq!(entries, playlist);
    let file = registry
        .track_link("https://files.example/song.mp3")
        .unwrap();
    assert_eq!(file.provider, "direct");
    assert_eq!(before.services().count(), 0);
    assert!(before.playlist_link(hits).is_none());
}

#[test]
fn malformed_or_credentialed_links_never_reach_providers() {
    let mut registry = ProviderRegistry::default();
    registry.register(TestService).unwrap();
    for domain in [
        "http://catalog.example",
        "https://a@catalog.example",
        "https://:b@catalog.example",
        "https://catalog.example:8080",
        "https://catal\nog.example",
    ] {
        assert!(registry.track_link(&format!("{domain}/song.mp3")).is_err());
        assert!(registry.playlist_link(&format!("{domain}/hits")).is_none());
    }
}

#[cfg(feature = "youtube")]
#[test]
fn saved_youtube_tracks_have_artwork_even_without_temporary_links() {
    let registry = super::youtube_registry();
    let youtube = registry.get("youtube").unwrap();
    let track = registry.bookmark(&registry.track_link(super::WEB).unwrap());
    assert!(track.artwork.is_none());
    for (large, file) in [(false, "hqdefault.jpg"), (true, "maxresdefault.jpg")] {
        let url = youtube.cover_url(&track.source_id, large).unwrap();
        assert_eq!(url, format!("https://i.ytimg.com/vi/AbC_9-Fxy78/{file}"));
        assert!(registry.artwork_url(youtube.id(), &url).is_some());
    }
    assert!(youtube.cover_url("../../secret", false).is_none());
}

#[cfg(feature = "youtube")]
#[test]
fn only_the_registered_provider_can_authorize_artwork() {
    let mut registry = super::youtube_registry();
    registry.register(TestService).unwrap();
    let cover = "https://i.ytimg.com/vi/abcdefghijk/mqdefault.jpg";
    assert!(registry.artwork_url("youtube", cover).is_some());
    assert!(registry.artwork_url("test-service", cover).is_none());
    assert!(registry.artwork_url("missing", cover).is_none());
    for url in [
        "https://i.ytimg.com.invalid/cover",
        "http://i.ytimg.com/cover",
        "https://user@i.ytimg.com/cover",
        "https://i.ytimg.com:9000/cover",
    ] {
        assert!(registry.artwork_url("youtube", url).is_none());
    }
}
