mod artist;

use super::*;
use crate::core::PlaybackSource;
use crate::plugins::providers::ProviderRegistry;

const ARTIST: &str = "https://music.hitmo.net/artists/4443713/albums";
const ALBUM: &str = "https://music.hitmo.net/album/4339744";
const TRACK: &str = "https://music.hitmo.net/track/9867134";
const SINGLE: &str = r#"f:{"tracks":[{"id":13598069,"fileId":14307597,"title":"мусор","artist":"playingtheangel","duration":188,"albumsList":[]}],"source":{"entity":"album","id":4437147,"pagination":{"page":1,"lastPage":1,"itemsPerPage":100,"totalItems":1}}}"#;

fn provider() -> HitmoProvider {
    HitmoProvider::new(crate::network::client().unwrap())
}

fn single() -> CatalogItem {
    CatalogItem {
        kind: CatalogKind::Album,
        id: "4437147".into(),
        title: "мусор".into(),
        subtitle: "Playingtheangel · 2026".into(),
        year: Some(2026),
    }
}

#[test]
fn discovery_ranks_album_dates_without_losing_undated_singles() {
    use crate::plugins::providers::release;
    let site = provider().site();
    let songs: Vec<media::Song> = serde_json::from_str(
        r#"[
            {"fileId":1,"title":"Single","artist":"A","duration":180,"albumsList":[]},
            {"fileId":2,"title":"Old","artist":"A","duration":180,
                "albumsList":[{"id":11,"title":"First","release":{"date":"2024-10-30"}}]},
            {"fileId":3,"title":"New","artist":"A","duration":180,
                "albumsList":[{"id":12,"title":"Second","release":{"date":"2025-01-03"}}]}
        ]"#,
    )
    .unwrap();
    let rows = songs
        .into_iter()
        .map(|song| site.dated_track(song).unwrap())
        .collect();
    let tracks = release::newest_first(rows);
    let titles: Vec<_> = tracks.iter().map(|t| t.title.as_str()).collect();
    assert_eq!(titles, ["New", "Old", "Single"]);
}

#[test]
fn mirror_changes_the_origin_but_not_identifiers() {
    let mut registry = ProviderRegistry::default();
    registry.register(provider()).unwrap();
    let hitmo = registry.get("hitmo").unwrap();
    let track = registry.track_link(TRACK).unwrap();
    let mirror = Url::parse("https://mirror.example.org").unwrap();
    hitmo.set_base_url(mirror.clone()).unwrap();
    assert_eq!(hitmo.base_url(), Some(mirror));
    for domain in ["mirror.example.org", "music.hitmo.net"] {
        let url = format!("https://{domain}/track/9867134");
        assert_eq!(registry.track_link(&url).unwrap(), track);
    }
    let (_, artist) = registry.catalog_link(ARTIST).unwrap();
    assert_eq!(artist.id, "4443713");
    assert_eq!(artist.kind, CatalogKind::Artist);
    let (_, album) = registry.catalog_link(ALBUM).unwrap();
    assert_eq!(album.id, "4339744");
    assert_eq!(album.kind, CatalogKind::Album);
    for url in [
        "https://music.hitmo.net.example.org/album/3",
        "https://music.hitmo.net/artists/2/other",
        "https://music.hitmo.net/album/0",
        "https://mirror.example.org/album/1%2F2",
    ] {
        assert!(registry.catalog_link(url).is_none());
    }
    assert!(
        registry
            .track_link("https://music.hitmo.net/track/-1")
            .is_err()
    );
    for invalid in [
        "https://user@example.org/",
        "https://host.example.org/path",
        "https://127.0.0.1",
        "http://example.org",
    ] {
        assert!(hitmo.set_base_url(Url::parse(invalid).unwrap()).is_err());
    }
}

#[tokio::test]
async fn artist_release_survives_missing_or_unrelated_song_albums() {
    let site = provider().site();
    let other = SINGLE.replace("[]", r#"[{"id":42,"title":"Other album"}]"#);
    for data in [SINGLE, &other] {
        let page = site
            .album_data(4437147, data, Some(single()))
            .await
            .unwrap();
        assert_eq!(page.title, "мусор");
        assert_eq!(page.subtitle, "Playingtheangel · 2026");
        assert_eq!(page.tracks.len(), 1);
        assert_eq!(page.tracks[0].id, "hitmo:14307597");
        assert_eq!(page.tracks[0].album, page.title);
    }
}

#[tokio::test]
async fn selected_release_cannot_mask_an_invalid_album_response() {
    let site = provider().site();
    let empty = r#"{"tracks":[],"source":{"entity":"album","id":4437147,"pagination":{"page":1,"lastPage":0,"itemsPerPage":100,"totalItems":0}}}"#;
    for data in [
        empty,
        &SINGLE.replace("4437147", "4437148"),
        &SINGLE.replace(r#""entity":"album""#, r#""entity":"artist""#),
        &SINGLE.replace(r#""totalItems":1"#, r#""totalItems":2"#),
        &SINGLE.replace("14307597", "0"),
    ] {
        assert!(
            site.album_data(4437147, data, Some(single()))
                .await
                .is_err()
        );
    }
}

#[tokio::test]
async fn single_link_uses_the_release_name_when_the_song_has_no_album() {
    let other = r#"{"__html":"{\"@type\":\"BreadcrumbList\"}"}"#;
    let header = r#"{"__html":"{\"@type\":\"MusicAlbum\",\"name\":\"мусор\",\"byArtist\":{\"name\":\"Playingtheangel\"},\"url\":\"https://music.hitmo.net/album/4437147\"}"}"#;
    let data = format!("{other}{header}{SINGLE}");
    let hitmo = provider();
    hitmo
        .set_base_url(Url::parse("https://mirror.example.org").unwrap())
        .unwrap();
    let site = hitmo.site();
    let page = site.album_data(4437147, &data, None).await.unwrap();
    assert_eq!(page.title, "мусор");
    assert_eq!(page.subtitle, "Playingtheangel");
    assert_eq!(page.tracks.len(), 1);
    assert_eq!(page.tracks[0].id, "hitmo:14307597");
    assert_eq!(page.tracks[0].album, page.title);
    let wrong = data.replace("/album/4437147", "/album/42");
    assert!(site.album_data(4437147, &wrong, None).await.is_err());
    let unrelated = data.replace("music.hitmo.net", "other.example.org");
    assert!(site.album_data(4437147, &unrelated, None).await.is_err());
}

#[tokio::test]
async fn album_tracks_use_file_id_and_expiring_media_not_row_id_or_stored_urls() {
    let hitmo = provider();
    let site = hitmo.site();
    let data = r#"f:{"tracks":[{"id":7956655,"fileId":9867134,"title":"Демиург","artist":"Джизус","duration":327,"bitrate":null,"albumsList":[{"id":4339744,"title":"Проводник","artist":"Джизус"}],"imageInfo":{"imageUrl":"https://s1.hitmo.net/cover.jpg"},"play":"https://p1.hitmo.net/song.mp3","download":"https://d1.hitmo.net/song.mp3"}],"source":{"entity":"album","id":4339744,"pagination":{"page":1,"lastPage":1,"itemsPerPage":100,"totalItems":1}}}"#;
    let page = site.album_data(4339744, data, None).await.unwrap();
    assert_eq!(page.title, "Проводник");
    let track = &page.tracks[0];
    assert_eq!(track.id, "hitmo:9867134");
    assert_eq!(track.duration_ms, 327000);
    assert_eq!(track.album, "Проводник");
    let saved = hitmo.bookmark(track);
    assert_eq!(
        saved.artwork.as_deref(),
        Some("https://s1.hitmo.net/cover.jpg")
    );
    assert!(!serde_json::to_string(&saved).unwrap().contains(".mp3"));
    let untrusted = Track {
        artwork: Some("https://s1.hitmo.net/cover.jpg?key=private".into()),
        ..saved.clone()
    };
    assert!(hitmo.bookmark(&untrusted).artwork.is_none());
    let sources = hitmo.sources(saved).await.unwrap();
    assert_eq!(
        sources[0].playback,
        PlaybackSource::Direct("hitmo", "https://p1.hitmo.net/song.mp3".into())
    );
    assert_eq!(
        sources[0].download.as_deref(),
        Some("https://d1.hitmo.net/song.mp3")
    );
    assert!(site.album_data(4339745, data, None).await.is_err());
    let incomplete = data.replace("totalItems\":1", "totalItems\":2");
    assert!(site.album_data(4339744, &incomplete, None).await.is_err());
    hitmo
        .set_base_url(Url::parse("https://mirror.example.org").unwrap())
        .unwrap();
    assert!(hitmo.site().media.get(9867134).is_none());
}

#[test]
fn exact_artist_precedes_namesakes_without_reordering_the_other_matches() {
    let mut entries: Vec<catalog::Album> = serde_json::from_str(
        r#"[{"id":1,"title":"Queenka","type":"artists"},
            {"id":2,"title":"Queen Wa$abii","type":"artists"},
            {"id":3,"title":"Queen","type":"artists"}]"#,
    )
    .unwrap();
    catalog::rank(&mut entries, "queen");
    let titles: Vec<_> = entries.iter().map(|row| row.title.as_str()).collect();
    assert_eq!(titles, ["Queen", "Queenka", "Queen Wa$abii"]);
}

#[test]
fn an_artist_without_releases_has_zero_album_pages() {
    let data =
        r#"{"list":[],"pagination":{"page":1,"lastPage":0,"itemsPerPage":60,"totalItems":0}}"#;
    assert!(pages::Pages::<catalog::Album>::first(data, r#""list":"#).is_ok());
}

#[test]
fn pagination_accepts_only_same_origin_static_chunk_paths() {
    let data = r#"
        {"src":"https://other.example/assets.js"}
        {"src":"/_next/static/chunks/../../outside.js"}
        {"src":"/_next/static/chunks/known_123.js"}
        {"src":"/_next/static/chunks/other.js?token=abc"}
    "#;
    assert_eq!(
        transport::scripts(data),
        ["/_next/static/chunks/known_123.js"]
    );
}

#[tokio::test]
async fn rejects_invalid_ids_and_unrelated_unsafe_media_before_network() {
    let hitmo = provider();
    for invalid in ["", "0", "-1", "abc", "1/2", "123?a=b"] {
        assert!(hitmo.metadata(invalid.into()).await.is_err());
    }
    assert!(hitmo.sources(Track::default()).await.is_err());
    assert!(
        hitmo
            .search("https://example.org".into(), 0, 10)
            .await
            .is_err()
    );
    for invalid in [
        "http://s1.hitmo.net/image.jpg",
        "https://s1.hitmo.net.example.org/image.jpg",
        "https://s1.hitmo.net/image.jpg?token=abc",
        "https://example.org/image.jpg",
    ] {
        assert!(!hitmo.allows_artwork(&Url::parse(invalid).unwrap()));
    }
}
