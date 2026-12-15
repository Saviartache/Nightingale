use super::*;
use crate::plugins::providers::ProviderRegistry;
use serde_json::json;

const TRACK: &str = "https://zaycev.net/pages/67170/6717082.shtml";

pub(super) fn provider() -> ZaycevProvider {
    ZaycevProvider::new(crate::network::client().unwrap())
}

#[test]
fn changing_the_origin_keeps_saved_ids_and_scopes_links() {
    let mut registry = ProviderRegistry::default();
    registry.register(provider()).unwrap();
    let service = registry.get("zaycev").unwrap();
    let old = registry.track_link(TRACK).unwrap();
    assert_eq!(old.id, "zaycev:6717082");
    assert_eq!(old.source_id, "6717082");
    let new = "https://music.example.org/pages/67170/6717082.shtml/?utm_source=share";
    assert!(registry.track_link(new).is_err());
    service
        .set_base_url(Url::parse("https://music.example.org").unwrap())
        .unwrap();
    assert_eq!(registry.track_link(new).unwrap(), old);
    assert_eq!(registry.track_link(TRACK).unwrap(), old);
    let (_, artist) = registry
        .catalog_link("https://music.example.org/artist/112983.shtml")
        .unwrap();
    assert_eq!(artist.id, "112983");
    assert_eq!(artist.kind, CatalogKind::Artist);
    let collection = "https://music.example.org/musicset/other/Some_Mix-11.shtml";
    let (_, id) = registry.playlist_link(collection).unwrap();
    assert_eq!(id, "other/Some_Mix-11");
    for url in [
        "http://example.org",
        "https://example.org/path",
        "https://example.org/?key=1",
        "https://user@example.org",
        "https://127.0.0.1",
    ] {
        assert!(service.set_base_url(Url::parse(url).unwrap()).is_err());
    }
    assert_eq!(registry.track_link(new).unwrap(), old);
    let default = service.default_base_url().unwrap();
    assert_eq!(default.trim_end_matches('/'), "https://zaycev.net");
    service.set_base_url(Url::parse(default).unwrap()).unwrap();
    assert!(registry.track_link(new).is_err());
    assert!(registry.playlist_link(collection).is_none());
}

#[tokio::test]
async fn malformed_sources_are_rejected_before_fetching() {
    let p = provider();
    for url in [
        "https://zaycev.net.example.org/pages/67170/6717082.shtml",
        "https://zaycev.net/pages/6717/6717082.shtml",
        "https://zaycev.net/pages/0/0.shtml",
        "https://zaycev.net/pages/1/0123.shtml",
        "https://zaycev.net/pages/1/123.shtml/extra",
        "https://zaycev.net/pages/1/%2F123.shtml",
    ] {
        assert!(p.track_link(&Url::parse(url).unwrap()).unwrap().is_none());
    }
    for id in ["", "0", "0123", "+123", "12/3", "12?3", "foreign:123"] {
        assert!(p.metadata(id.into()).await.is_err());
    }
    for id in ["../bad", "one/two/three", "one/%2e", "one/?"] {
        assert!(p.playlist(id.into()).await.is_err());
    }
    assert!(p.search("https://example.org".into(), 0, 10).await.is_err());
    assert!(p.search("test".into(), 200, 1).await.unwrap().is_empty());
    assert!(p.search("test".into(), 0, 0).await.unwrap().is_empty());
    let mut track = p.track_link(&Url::parse(TRACK).unwrap()).unwrap().unwrap();
    track.source_id = "123".into();
    assert!(p.sources(track.clone()).await.is_err());
    assert!(p.downloads(track).await.is_err());
}

#[test]
fn mirror_artwork_is_scoped_to_its_own_image_server() {
    let p = provider();
    let image = Url::parse("https://cdnimg.music.example.org/commonImage/album/1.jpg").unwrap();
    assert!(!p.allows_artwork(&image));
    p.set_base_url(Url::parse("https://music.example.org").unwrap())
        .unwrap();
    assert!(p.allows_artwork(&image));
    let other = Url::parse("https://cdnimg.example.org/commonImage/album/1.jpg").unwrap();
    assert!(!p.allows_artwork(&other));
    let original = Url::parse("https://cdnimg.zaycev.net/commonImage/album/1.jpg").unwrap();
    assert!(p.allows_artwork(&original));
}

#[test]
fn reads_only_the_ordered_playlist_and_preserves_local_artwork() {
    let state = json!({"playlist":{
        "trackIds": {"recommends": [302, 101, 302]},
        "info": {
            "101": {"track":"First","artistName":"One","duration":"01:12","bitrate":192},
            "302": {"track":"Second","artistName":"Two","duration":"03:35","bitrate":320,
                "bigImageJpg":"https://cdnimg.unrelated.org/commonImage/album/2.jpg",
                "imageJpg":"https://cdnimg.zaycev.net/commonImage/album/1.jpg"},
            "501": {"track":"Unrelated","artistName":"Other"}
        }
    }});
    let p = provider();
    let items = tracks(&p.site(), &state, "recommends").unwrap();
    assert_eq!(items.len(), 3);
    assert_eq!(items[0], items[2]);
    assert_eq!(items[0].id, "zaycev:302");
    assert_eq!(items[0].duration_ms, 215_000);
    assert_eq!(items[0].bitrate_kbps(), Some(320));
    assert_eq!(items[1].artist, "One");
    assert_eq!(
        items[0].artwork.as_deref(),
        Some("https://cdnimg.zaycev.net/commonImage/album/1.jpg")
    );
    let mut saved = p.bookmark(&items[0]);
    assert!(saved.artwork.is_none());
    saved.artwork = Some("covers/local.jpg".into());
    assert_eq!(p.bookmark(&saved), saved);
    assert!(tracks(&p.site(), &state, "missing").is_err());
    for url in [
        "https://cdnimg.zaycev.net.invalid/commonImage/a.jpg",
        "https://cdnimg.zaycev.net/commonImage/a.jpg?signed=1",
        "https://cdnimg.zaycev.net/other/a.jpg",
        "http://cdnimg.zaycev.net/commonImage/a.jpg",
    ] {
        assert!(!p.allows_artwork(&Url::parse(url).unwrap()));
    }
}
