use super::*;
use serde_json::{Value, json};

fn release() -> Value {
    json!({
        "server": "dn601302.us.archive.org",
        "dir": "/0/items/DWK123",
        "metadata": {
            "identifier": "DWK123", "mediatype": "audio",
            "creator": ["Composer"], "title": "Album"
        },
        "files": [
            {"name":"disc/Track + 2.mp3", "title":"B", "track":"2/2",
             "format":"VBR MP3", "length":"230.42", "artist":"Guest"},
            {"name":"a.mp3", "title":"A", "track":"01",
             "format":"VBR MP3", "length":"01:02:03.5", "bitrate":"320"},
            {"name":"cover.jpg", "format":"JPEG"},
            {"name":"restricted.mp3", "format":"VBR MP3", "private":"true"},
            {"name":"../escape.mp3", "format":"VBR MP3"},
            {"name":"other.mp3", "format":"MPEG4"},
            {"name":"empty.mp3", "format":"VBR MP3", "size":"0"}
        ]
    })
}

#[test]
fn links_are_stable_across_public_pages_and_downloads() {
    let provider = ArchiveProvider::new(Client::new());
    let link = |path| Url::parse(&format!("https://archive.org/{path}")).unwrap();
    let album = link("details/DWK123/?ref=test");
    assert_eq!(provider.playlist_link(&album).as_deref(), Some("DWK123"));
    assert!(provider.track_link(&album).unwrap().is_none());
    for path in [
        "details/DWK123/disc/Track+%2B+2.mp3",
        "download/DWK123/disc/Track%20+%202.mp3?download=1",
    ] {
        let url = link(path);
        assert!(provider.playlist_link(&url).is_none());
        let track = provider.track_link(&url).unwrap().unwrap();
        assert_eq!(track.id, "archive:DWK123/disc/Track + 2.mp3");
        let original = links::original(&track.source_id).unwrap();
        assert_eq!(
            provider.track_link(&original).unwrap().as_ref(),
            Some(&track)
        );
        let cover = provider.cover_url(&track.source_id, false).unwrap();
        assert_eq!(cover, "https://archive.org/services/img/DWK123");
        assert!(provider.allows_artwork(&Url::parse(&cover).unwrap()));
    }
}

#[test]
fn refuses_untrusted_paths_and_foreign_artwork() {
    let provider = ArchiveProvider::new(Client::new());
    for raw in [
        "http://archive.org/details/DWK123",
        "https://archive.org.evil.invalid/download/DWK123/song.mp3",
        "https://user@archive.org/details/DWK123",
        "https://archive.org:9000/details/DWK123",
        "https://archive.org/download/_item/song.mp3",
        "https://archive.org/download/DWK123/disc%2Fsong.mp3",
        "https://archive.org/details/DWK123/track%5Cfile.mp3",
        "https://archive.org/details/DWK123/track%00file.mp3",
        "https://archive.org/details/DWK123/track%ZZfile.mp3",
        "https://archive.org/download/DWK123/track.exe",
        "https://archive.org/services/img/DWK123?url=evil",
    ] {
        let url = Url::parse(raw).unwrap();
        assert!(provider.track_link(&url).ok().flatten().is_none(), "{raw}");
        assert!(provider.playlist_link(&url).is_none(), "{raw}");
        assert!(!provider.allows_artwork(&url), "{raw}");
    }
}

#[tokio::test]
async fn ordered_public_tracks_resolve_only_to_their_own_archive_files() {
    let provider = ArchiveProvider::new(Client::new());
    let album = Album::parse("DWK123", &release()).unwrap();
    provider.remember(Arc::new(album));
    let tracks = provider.playlist("DWK123".into()).await.unwrap();
    assert_eq!(tracks.len(), 2);
    assert_eq!(tracks[0].title, "A");
    assert_eq!(tracks[0].artist, "Composer");
    assert_eq!(tracks[0].album, "Album");
    assert_eq!(tracks[0].duration_ms, 3_723_500);
    assert_eq!(tracks[0].bitrate_kbps(), Some(320));
    let mut track = provider.metadata(tracks[1].id.clone()).await.unwrap();
    assert_eq!(track, tracks[1]);
    assert_eq!(track.artist, "Guest");
    assert_eq!(track.duration_ms, 230_420);
    assert!(track.artwork.is_none());
    assert!(provider.downloads(track.clone()).await.is_err());
    let source = provider.play(track.clone()).await.unwrap();
    let PlaybackSource::Direct("archive", url) = source else {
        panic!("expected direct archive stream");
    };
    assert_eq!(
        url,
        "https://dn601302.us.archive.org/0/items/DWK123/disc/Track%20+%202.mp3"
    );
    assert!(crate::network::stream_url(&url).is_ok());
    track.id = tracks[0].id.clone();
    assert!(provider.play(track).await.is_err());
    assert!(
        provider
            .metadata("DWK123/restricted.mp3".into())
            .await
            .is_err()
    );
    assert!(provider.playlist("../id".into()).await.is_err());
}

#[test]
fn refuses_mismatched_closed_and_hostile_metadata() {
    for (pointer, value) in [
        ("/server", "ia800001.us.archive.org.invalid"),
        ("/server", "user@dn601302.us.archive.org"),
        ("/dir", "/0/items/other"),
        ("/dir", "/../items/DWK123"),
        ("/metadata/identifier", "other"),
        ("/metadata/mediatype", "texts"),
    ] {
        let mut data = release();
        *data.pointer_mut(pointer).unwrap() = json!(value);
        assert!(Album::parse("DWK123", &data).is_err(), "{pointer}");
    }
    let mut data = release();
    data["metadata"]["access-restricted-item"] = json!("true");
    assert!(Album::parse("DWK123", &data).is_err());
    data["metadata"]["access-restricted-item"] = json!(false);
    data["is_dark"] = json!(true);
    assert!(Album::parse("DWK123", &data).is_err());
}

#[test]
fn search_limits_fanout_and_pages_only_matching_tracks_in_order() {
    let response = json!({"response":{"docs":[
        {"identifier":"DWK123"}, {"identifier":"../id"},
        {"identifier":"DWK123"}, {"identifier":"outside"}
    ]}});
    assert_eq!(
        search::identifiers(&response.to_string()).unwrap(),
        ["DWK123"]
    );
    assert!(search::identifiers("{}").is_err());
    let albums = [Arc::new(Album::parse("DWK123", &release()).unwrap())];
    let songs = &albums[0].tracks;
    assert_eq!(search::page(&albums, "album", 0, 1), &songs[..1]);
    assert_eq!(search::page(&albums, "album", 1, 10), &songs[1..]);
    assert_eq!(search::page(&albums, "guest", 0, 10), &songs[1..]);
    assert!(search::page(&albums, "nobody", 0, 10).is_empty());
}

#[tokio::test]
async fn invalid_searches_and_sources_are_rejected_before_fetching() {
    let service = ArchiveProvider::new(Client::new());
    for query in [
        "https://example.org/",
        "spotify:track:example",
        "title\nmore",
        "!!!",
        &"x".repeat(513),
    ] {
        assert!(service.search(query.into(), 0, 10).await.is_err());
    }
    for (offset, limit) in [(200, 1), (0, 0), (usize::MAX, usize::MAX)] {
        let tracks = service
            .search("artist".into(), offset, limit)
            .await
            .unwrap();
        assert!(tracks.is_empty());
    }
    assert!(
        service
            .metadata("archive:id/../x.mp3".into())
            .await
            .is_err()
    );
    assert!(service.sources(Track::default()).await.is_err());
    assert!(service.open_original(Track::default()).await.is_err());
}
