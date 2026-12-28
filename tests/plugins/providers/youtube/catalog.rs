use super::{MusicProvider, YouTubeMusicProvider};
use crate::plugins::providers::{CatalogItem, CatalogKind};
use reqwest::{Client, Url};

const CHANNEL: &str = "UCr_iyUANcn9OX_yy9piYoLw";
const ALBUM: &str = "MPREb_yXhSI4FCUo6";
const LIST: &str = "OLAK5uy_nc6afxSnmK8OFML8dF9q_0D1MBMXsGnL4";

#[test]
fn routes_music_links_without_turning_tracks_or_ordinary_playlists_into_albums() {
    let provider = YouTubeMusicProvider::new(Client::new());
    let caps = provider.capabilities();
    assert!(caps.artists && caps.albums);
    for (path, kind, id) in [
        (format!("channel/{CHANNEL}"), CatalogKind::Artist, CHANNEL),
        (format!("browse/{CHANNEL}"), CatalogKind::Artist, CHANNEL),
        ("@Radiohead".to_owned(), CatalogKind::Artist, "@Radiohead"),
        (format!("browse/{ALBUM}"), CatalogKind::Album, ALBUM),
        (format!("playlist?list={LIST}"), CatalogKind::Album, LIST),
    ] {
        let url = Url::parse(&format!("https://music.youtube.com/{path}")).unwrap();
        let item = provider.catalog_link(&url).unwrap();
        assert_eq!(item.kind, kind);
        assert_eq!(item.id, id);
    }
    for raw in [
        "https://music.youtube.com/channel/UC",
        "https://music.youtube.com/@",
        "https://music.youtube.com/@bad%2Fname",
        "https://music.youtube.com/@bad%",
        "https://music.youtube.com/@bad%0dname",
        "https://music.youtube.com/browse/MPREb_yXhSI4FCUo6%2Fmore",
        "https://music.youtube.com/browse/MPREb_yXhSI4FCUo6/videos",
        "https://music.youtube.com.invalid/browse/MPREb_yXhSI4FCUo6",
        "https://music.youtube.com/playlist?list=PLabc",
        "https://music.youtube.com/watch?v=abcdefghijk&list=OLAK5uy_nc6afxSnmK8OFML8dF9q_0D1MBMXsGnL4",
    ] {
        assert!(provider.catalog_link(&Url::parse(raw).unwrap()).is_none());
    }
}

#[tokio::test]
async fn refuses_urls_as_queries_and_mismatched_entity_ids() {
    let provider = YouTubeMusicProvider::new(Client::new());
    for query in ["https://example.org", "A\nB", &"A".repeat(1025)] {
        let hits = provider
            .search_catalog(CatalogKind::Artist, query.into(), 0, 10)
            .await;
        assert!(hits.is_err());
    }
    let item = CatalogItem {
        kind: CatalogKind::Album,
        id: CHANNEL.into(),
        title: String::new(),
        subtitle: String::new(),
        year: None,
    };
    assert!(provider.browse(item).await.is_err());
}
