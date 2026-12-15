use crate::core::Track;
use crate::database::Database;
use crate::plugins::providers::{ProviderRegistry, YandexMusicProvider, builtins};
use crate::storage::Storage;

#[tokio::test]
async fn signed_out_service_is_only_in_settings_and_cannot_stream() {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let db = Database::open(&storage).unwrap();
    let providers = builtins(db, crate::network::client().unwrap()).unwrap();
    let registered = providers
        .registered_remote()
        .find(|p| p.id() == "yandex")
        .unwrap();
    assert!(!registered.account().unwrap().signed_in());
    assert!(providers.remote().all(|p| p.id() != "yandex"));
    assert!(providers.services().all(|p| p.id() != "yandex"));
    let url = "https://music.yandex.ru/track/10994777";
    let track = registered
        .track_link(&reqwest::Url::parse(url).unwrap())
        .unwrap()
        .unwrap();
    assert!(!providers.can_stream(&track));
    assert!(providers.track_link(url).unwrap_err().contains("Войдите"));
    let playlist = "https://music.yandex.ru/users/test/playlists/1";
    let artist = "https://music.yandex.ru/artist/1";
    assert!(providers.playlist_link(playlist).is_none());
    assert!(providers.catalog_link(artist).is_none());
    for raw in [playlist, artist] {
        assert!(providers.track_link(raw).unwrap_err().contains("Войдите"));
    }
    for _ in 0..2 {
        let error = providers.resolve(track.clone(), false).await.unwrap_err();
        assert!(error.contains("Войдите"));
    }
    let mut local = track;
    local.local_path = Some("music/local.mp3".into());
    assert!(matches!(
        providers.resolve(local, false).await.unwrap(),
        crate::core::PlaybackSource::Local(_)
    ));
}

#[test]
fn service_links_and_artwork_are_scoped_to_yandex() {
    let mut providers = ProviderRegistry::default();
    providers
        .register(YandexMusicProvider::signed_in_for_test())
        .unwrap();
    let service = providers.services().find(|p| p.id() == "yandex").unwrap();
    let caps = service.capabilities();
    assert!(caps.playback && caps.search && caps.playlists && caps.metadata);
    assert!(caps.temporary_urls && !caps.download);
    let url = "https://music.yandex.ru/album/1193829/track/10994777?utm_source=share";
    let mut track = providers.track_link(url).unwrap();
    assert_eq!(track.id, "yandex:10994777");
    assert_eq!(track.source_id, "10994777");
    assert_eq!(providers.badge(&track).name, "Яндекс Музыка");
    assert!(providers.can_stream(&track));
    assert_eq!(
        providers
            .track_link("https://music.yandex.ru/track/10994777/")
            .unwrap(),
        track
    );
    for raw in [
        "https://music.yandex.ru.evil.org/track/123",
        "https://music.yandex.ru/track/12%2F3",
        "https://music.yandex.ru/track/0",
        "https://music.yandex.ru/album/no/track/123",
        "https://music.yandex.ru/track/123/extra",
        "https://music.yandex.ru/users/../playlists/bad",
        "https://music.yandex.ru/users/%2F/playlists/1000",
    ] {
        assert!(providers.track_link(raw).is_err());
        assert!(providers.playlist_link(raw).is_none());
    }
    let uuid = "ge.d7aed00b-5de3-4973-873d-a950bd03e0fb";
    for (path, id) in [
        (
            "users/yamusic-top/playlists/1000".into(),
            "yamusic-top/1000",
        ),
        (format!("playlists/{uuid}"), uuid),
    ] {
        let link = format!("https://music.yandex.ru/{path}?utm_source=copy");
        assert_eq!(providers.playlist_link(&link), Some(("yandex", id.into())));
    }
    let cover = "https://avatars.yandex.net/get-music-content/123/abc/400x400";
    track.artwork = Some(cover.into());
    assert!(providers.artwork_url("yandex", cover).is_some());
    assert_eq!(providers.bookmark(&track), track);
    track.artwork = Some(format!("{cover}?token=private"));
    assert!(providers.bookmark(&track).artwork.is_none());
    providers.apply_disabled(&["yandex".into()].into());
    assert!(providers.track_link(url).is_err());
    assert!(!providers.can_stream(&track));
    providers.apply_disabled(&Default::default());
    assert!(providers.services().all(|p| p.id() != "yandex"));
    assert!(providers.track_link(url).is_err());
    assert!(!providers.can_stream(&track));
    assert_eq!(providers.badge(&track).name, "Яндекс Музыка");
}

#[tokio::test]
async fn mismatched_ids_are_rejected_before_io() {
    use super::{MusicProvider, YandexMusicProvider};
    let provider = YandexMusicProvider::new(crate::network::client().unwrap());
    let track = Track {
        id: "yandex:321".into(),
        provider: "yandex".into(),
        source_id: "123".into(),
        ..Track::default()
    };
    assert!(provider.sources(track.clone()).await.is_err());
    assert!(provider.open_original(track).await.is_err());
    assert!(provider.metadata("../other".into()).await.is_err());
}
