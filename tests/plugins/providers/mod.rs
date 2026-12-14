use super::{DirectProvider, LocalLibraryProvider, MusicProvider, ProviderEvent, ProviderRegistry};
#[cfg(feature = "youtube")]
use super::{YouTubeMusicProvider, youtube};
use crate::core::{PlaybackSource, Track};
use crate::database::Database;
use crate::downloads::Download;
use crate::library;
use crate::storage::Storage;

mod registry;

#[cfg(feature = "youtube")]
const WEB: &str = "https://music.youtube.com/watch?v=AbC_9-Fxy78";

#[cfg(feature = "youtube")]
#[test]
fn playlist_links_use_the_public_playlist_route_only() {
    let id = "PL_1AbC-abc";
    for domain in ["www.youtube.com", "music.youtube.com"] {
        let link = format!("https://{domain}/playlist?list={id}&si=ignored");
        assert_eq!(youtube::playlist_link(&link).as_deref(), Some(id));
        assert!(youtube::from_link(&link).is_none());
    }
    for invalid in [
        "https://www.youtube.com/watch?v=AbC_9-Fxy78&list=PLabc",
        "https://www.youtube.com/playlist?list=PLabc&list=PLxyz",
        "http://www.youtube.com/playlist?list=PLabc",
        "https://music.youtube.com.invalid/playlist?list=PLabc",
        "https://:a@www.youtube.com/playlist?list=PLabc",
        "https://www.youtube.com:8443/playlist?list=PLabc",
        "https://youtu.be/playlist?list=PLabc",
        "https://www.youtube.com/playlist?list=a%2Fb",
        "https://www.youtube.com/playlist?list=",
    ] {
        assert!(youtube::playlist_link(invalid).is_none(), "{invalid}");
    }
}

#[test]
fn registry_rejects_duplicate_and_unknown_providers() {
    let mut registry = ProviderRegistry::default();
    assert!(registry.get("missing").is_err());
    registry.register(DirectProvider).unwrap();
    assert!(registry.register(DirectProvider).is_err());
    assert_eq!(registry.iter().count(), 1);
    assert_eq!(registry.get("direct").unwrap().id(), "direct");
}

#[tokio::test]
async fn local_copy_takes_priority_even_when_provider_is_unregistered() {
    let mut registry = ProviderRegistry::default();
    let url = "https://example.net/song.flac";
    let mut track = Download::direct(url).unwrap().track;
    let local = "music/copy.flac".to_owned();
    track.local_path = Some(local.clone());
    assert_eq!(
        registry.resolve(track.clone(), false).await.unwrap(),
        PlaybackSource::Local(local)
    );
    assert!(registry.resolve(track.clone(), true).await.is_err());
    registry.register(DirectProvider).unwrap();
    assert_eq!(
        registry.resolve(track.clone(), true).await.unwrap(),
        PlaybackSource::Direct("direct", url.into())
    );
    let provider = registry.get("direct").unwrap();
    let caps = provider.capabilities();
    assert!(caps.playback && caps.download && caps.filtering);
    let sources = provider.downloads(track).await.unwrap();
    assert_eq!(sources[0].download.as_deref(), Some(url));
    assert_eq!(sources[0].format, "flac");
    assert!(provider.search("music".into(), 0, 5).await.is_err());
    assert!(provider.subscribe().is_err());
}

#[cfg(feature = "youtube")]
#[test]
fn youtube_links_are_canonical_and_host_scoped() {
    let expected = youtube::from_link(WEB).unwrap();
    for link in [
        "https://youtu.be/AbC_9-Fxy78?t=2",
        "https://www.youtube.com/watch?list=X&v=AbC_9-Fxy78",
        "https://youtube.com/watch?v=AbC_9-Fxy78#foo",
    ] {
        assert_eq!(youtube::from_link(link).unwrap(), expected);
    }
    for invalid in [
        "http://youtu.be/AbC_9-Fxy78",
        "https://youtu.be/AbC_9-Fxy78/other",
        "https://music.youtube.com.invalid/watch?v=AbC_9-Fxy78",
        "https://user@music.youtube.com/watch?v=AbC_9-Fxy78",
        "https://:x@music.youtube.com/watch?v=AbC_9-Fxy78",
        "https://music.youtube.com:8443/watch?v=AbC_9-Fxy78",
        "https://music.youtube.com/watch?v=AbC_9%2FFxy78",
        "https://music.youtube.com/watch?v=short",
    ] {
        assert!(youtube::from_link(invalid).is_none(), "{invalid}");
    }
    assert!(youtube::from_link(&format!("{WEB}&v=AbC_9-Fxy78")).is_none());
}

#[cfg(feature = "youtube")]
#[tokio::test]
async fn youtube_bookmark_keeps_metadata_but_no_temporary_urls() {
    let provider = YouTubeMusicProvider::new(reqwest::Client::new());
    let caps = provider.capabilities();
    assert!(caps.search && caps.playback && caps.metadata && caps.temporary_urls);
    assert!(caps.playlists);
    assert!(provider.playlists().await.is_err());
    assert!(provider.playlist("not/an/id".into()).await.is_err());
    assert!(caps.download && caps.filtering && !caps.sync && !caps.favorites);
    assert!(provider.favorites().await.is_err());
    assert!(provider.sync().await.is_err());
    let tracks = provider.search(WEB.into(), 0, 1).await.unwrap();
    let track = &tracks[0];
    assert_eq!(track.id, "youtube:AbC_9-Fxy78");
    assert!(provider.downloads(Track::default()).await.is_err());
    assert!(provider.sources(Track::default()).await.is_err());
    let remote = Track {
        title: "Remote title".into(),
        favorite: true,
        artwork: Some("https://i.ytimg.com/img.jpg".into()),
        ..track.clone()
    };
    let saved = provider.bookmark(&remote);
    assert_eq!(saved.id, track.id);
    assert_eq!(saved.source_id, track.source_id);
    assert!(saved.favorite);
    assert_eq!(saved.title, remote.title);
    assert!(saved.artwork.is_none());
}

#[tokio::test]
async fn local_provider_serves_its_catalog_and_publishes_changes_offline() {
    let root = tempfile::tempdir().unwrap();
    let storage = Storage::at(root.path().join("store")).unwrap();
    let db = Database::open(&storage).unwrap();
    let provider = LocalLibraryProvider::new(db.clone());
    let caps = provider.capabilities();
    assert!(caps.library && caps.playlists && caps.favorites && caps.search);
    assert!(!caps.temporary_urls && !caps.download);
    assert!(provider.sources(Track::default()).await.is_err());
    let path = root.path().join("Мелодия.wav");
    std::fs::write(&path, library::tests::wav()).unwrap();
    let item = library::import(&storage, &db, path).await.unwrap();
    assert_eq!(provider.metadata(item.id.clone()).await.unwrap(), item);
    let page = provider.search("мел".into(), 0, 5).await.unwrap();
    assert_eq!(page, provider.library(0, 10).await.unwrap());
    assert_eq!(page, provider.recommendations().await.unwrap());
    assert_eq!(
        provider.play(item.clone()).await.unwrap(),
        PlaybackSource::Local(item.local_path.unwrap())
    );
    let playlist = db.create_playlist("Test".into()).await.unwrap();
    db.add_to_playlist(playlist, item.id.clone()).await.unwrap();
    assert_eq!(provider.playlist(playlist.to_string()).await.unwrap(), page);
    assert!(provider.playlist("invalid".into()).await.is_err());
    let mut events = provider.subscribe().unwrap();
    provider.favorite(item.id, true).await.unwrap();
    assert!(matches!(
        events.try_recv(),
        Ok(ProviderEvent::LibraryChanged)
    ));
    assert_eq!(provider.favorites().await.unwrap().len(), 1);
}
