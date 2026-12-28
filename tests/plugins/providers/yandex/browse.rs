use super::*;
use crate::plugins::providers::{MusicProvider, YandexMusicProvider};
use serde_json::json;

#[tokio::test]
async fn provider_advertises_discovery_and_rejects_bad_queries_before_io() {
    let service = YandexMusicProvider::new(crate::network::client().unwrap());
    for kind in [CatalogKind::Artist, CatalogKind::Album] {
        assert!(service.capabilities().supports(kind));
        for query in ["https://example.org", "A\nB", &"A".repeat(1025)] {
            let result = service.search_catalog(kind, query.into(), 0, 10).await;
            assert!(result.is_err());
        }
        let invalid = CatalogItem {
            kind,
            id: "1/2".into(),
            title: String::new(),
            subtitle: String::new(),
            year: None,
        };
        assert!(service.browse(invalid).await.is_err());
    }
}

#[test]
fn routes_artist_and_album_links_without_claiming_tracks() {
    for (path, kind) in [
        ("artist/42?utm_source=share", CatalogKind::Artist),
        ("artist/42/albums", CatalogKind::Artist),
        ("album/42/", CatalogKind::Album),
    ] {
        let url = Url::parse(&format!("https://music.yandex.ru/{path}")).unwrap();
        let item = from_url(&url).unwrap();
        assert_eq!(item.kind, kind);
        assert_eq!(item.id, "42");
    }
    for link in [
        "https://music.yandex.ru/album/42/track/1",
        "https://music.yandex.ru/album/42%2Ftrack",
        "https://music.yandex.ru/artist/0",
        "https://music.yandex.ru/artist/42/unknown",
        "https://music.yandex.ru.invalid/album/42",
    ] {
        assert!(from_url(&Url::parse(link).unwrap()).is_none(), "{link}");
    }
}

#[test]
fn search_items_validate_ids_and_show_album_credits() {
    let artist = json!({"id": "42", "name": "Утро", "genres": ["pop"]});
    let result = artist_item(&artist).unwrap();
    assert_eq!(result.kind, CatalogKind::Artist);
    assert_eq!(result.title, "Утро");
    let album = json!({"id": 25, "title": "Свет", "artists": [artist], "year": 2024});
    let result = album_item(&album).unwrap();
    assert_eq!(result.kind, CatalogKind::Album);
    assert_eq!(result.subtitle, "Утро · 2024");
    assert_eq!(result.year, Some(2024));
    assert!(album_item(&json!({"id": "25/../", "title": "Unknown"})).is_none());
    assert!(artist_item(&json!({"id": 10, "name": "  "})).is_none());
}

#[test]
fn discography_checks_pages_and_keeps_service_order() {
    let mut list = Discography::default();
    let albums = (1..=100)
        .rev()
        .map(|n| json!({"id": n, "title": "A", "artists": [{"id": 42}]}))
        .collect::<Vec<_>>();
    let first = json!({"pager":{"page":0,"total":101,"perPage":100},"albums":albums});
    assert!(!list.append(&first, 0, "42").unwrap());
    let last = json!({
        "pager":{"page":1,"total":101,"perPage":100},
        "albums":[{"id":"101","title":"B","artists":[{"id":"42"}]}]
    });
    for (key, value) in [("page", 0), ("total", 102), ("perPage", 0)] {
        let mut broken = last.clone();
        broken["pager"][key] = json!(value);
        assert!(list.append(&broken, 1, "42").is_err());
    }
    let mut duplicate = last.clone();
    duplicate["albums"][0]["id"] = json!(100);
    assert!(list.append(&duplicate, 1, "42").is_err());
    assert!(list.append(&last, 1, "42").unwrap());
    assert_eq!(list.albums.len(), 101);
    assert_eq!(list.albums[0].id, "100");
    assert_eq!(list.albums[100].id, "101");
}

#[test]
fn artist_page_verifies_identity_and_displays_only_available_popular_tracks() {
    let info = json!({
        "artist":{"id":"42","name":"Утро"},
        "popularTracks":[
            {"id":25,"title":"Свет"},
            {"id":26,"title":"День","available":false}
        ]
    });
    let page = artist_page(&info, "42", vec![]).unwrap();
    assert_eq!(page.title, "Утро");
    assert_eq!(page.tracks.len(), 1);
    assert_eq!(page.tracks[0].id, "yandex:25");
    assert!(artist_page(&info, "4", vec![]).is_err());
}

#[test]
fn discography_rejects_missing_unrelated_or_excessive_releases() {
    let mut page = json!({
        "pager":{"page":0,"total":1,"perPage":1},
        "albums":[{"id":1,"title":"A","artists":[{"id":42}]}]
    });
    assert!(Discography::default().append(&page, 0, "42").unwrap());
    assert!(Discography::default().append(&page, 0, "15").is_err());
    page["albums"] = json!([]);
    assert!(Discography::default().append(&page, 0, "42").is_err());
    page["pager"]["total"] = json!(1001);
    assert!(Discography::default().append(&page, 0, "42").is_err());
    page["pager"] = json!({"page":0,"total":0,"perPage":0});
    assert!(Discography::default().append(&page, 0, "42").unwrap());
}

#[test]
fn album_loads_every_disc_and_rejects_incomplete_or_unavailable_data() {
    let mut data = json!({
        "id":12, "title":"Альбом", "trackCount":2,
        "volumes":[
            [{"id":45,"title":"Первая","albums":[{"id":"12"}]}],
            [{"id":"3","title":"Вторая","albums":[{"id":12}]}]
        ]
    });
    let album = album_page(&data, "12").unwrap();
    assert_eq!(album.tracks.len(), 2);
    assert_eq!(album.tracks[0].id, "yandex:45");
    assert_eq!(album.tracks[1].id, "yandex:3");
    assert_eq!(album.tracks[1].album, "Альбом");
    assert!(album_page(&data, "42").is_err());
    for count in [0, 1, 3, 501] {
        data["trackCount"] = json!(count);
        assert!(album_page(&data, "12").is_err());
    }
    data["trackCount"] = json!(2);
    data["volumes"][1][0]["albums"][0]["id"] = json!(99);
    assert!(album_page(&data, "12").is_err());
    data["volumes"][1][0]["albums"][0]["id"] = json!(12);
    data["volumes"][0][0]["available"] = json!(false);
    assert!(album_page(&data, "12").is_err());
}
