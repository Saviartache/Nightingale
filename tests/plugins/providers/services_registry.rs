use super::{Database, ProviderRegistry, Storage};
use crate::plugins::providers::{CatalogItem, CatalogKind};
use crate::plugins::providers::{MusicProvider, builtins};
use reqwest::Url;

const LINKS: &[(&str, &str)] = &[
    ("amazon_music", "music.amazon.com/tracks/B00CRMX6K0"),
    ("anghami", "play.anghami.com/song/28325999"),
    ("audiomack", "audiomack.com/doskywrld/song/free"),
    (
        "bandcamp",
        "memoriarecords.bandcamp.com/track/olekhar-api-call",
    ),
    ("boomplay", "www.boomplay.com/songs/10001"),
    ("deezer", "www.deezer.com/en/track/3135556"),
    ("jamendo", "www.jamendo.com/track/1337174/beers-over-tears"),
    ("jiosaavn", "www.jiosaavn.com/song/song-name/IQsNdxAGBUc"),
    (
        "kion_music",
        "music.mts.ru/artist/7720485/albums/39057337/144870459",
    ),
    ("melon", "www.melon.com/song/detail.htm?songId=603791378"),
    (
        "mixcloud",
        "www.mixcloud.com/jjsauma/ambient-dub-selection-4/",
    ),
    ("netease_cloud_music", "music.163.com/song?id=186016"),
    (
        "pandora",
        "www.pandora.com/artist/example/album/song/TRabcdef123456789",
    ),
    (
        "promodj",
        "promodj.com/dja.r.1.o.n/tracks/8010161/Evgenarion_Art_Rock_178",
    ),
    ("qobuz", "open.qobuz.com/track/26707741"),
    ("qq_music", "y.qq.com/n/ryqq/songDetail/0039MnYb0qxYhV"),
    ("radio101", "101.ru/radio/channel/160"),
    ("realmusic", "www.realmusic.ru/id207566/music/2123082/"),
    ("tidal", "tidal.com/track/580223847"),
    ("tophit", "tophit.com/ru/tracks/251446"),
    ("vk_music", "vk.com/audio-12345_174538"),
    ("wink_music", "music.wink.ru/track/181143022"),
    ("zvuk", "zvuk.com/track/2033062"),
];

fn registry() -> (tempfile::TempDir, ProviderRegistry) {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let db = Database::open(&storage).unwrap();
    (temp, builtins(db, reqwest::Client::new()).unwrap())
}

fn registered<'a>(registry: &'a ProviderRegistry, id: &str) -> &'a dyn MusicProvider {
    registry.registered_remote().find(|p| p.id() == id).unwrap()
}

#[test]
fn only_full_native_services_are_offered_for_playback() {
    let (_temp, registry) = registry();
    for (id, link) in LINKS {
        let provider = registered(&registry, id);
        let native = provider.capabilities().playback;
        if native {
            assert!(provider.capabilities().search, "{id}");
            if *id == "bandcamp" {
                assert!(provider.capabilities().recommendations);
            }
        }
        assert_eq!(registry.find(id).is_some(), native, "{id}");
        assert_eq!(registry.services().any(|p| p.id() == *id), native, "{id}");
        assert!(!provider.description().contains("ссылк"));
        assert!(!provider.description().contains("сайте"));
        if matches!(*id, "deezer" | "jiosaavn") {
            assert!(!native);
            assert!(provider.description().contains("По подписке"));
        }
        if !native {
            assert!(registry.track_link(&format!("https://{link}")).is_err());
        }
    }
}

#[tokio::test]
async fn service_catalogs_preserve_the_host_kind_and_stable_identifier() {
    let (_temp, registry) = registry();
    use CatalogKind::{Album, Artist};
    for (provider, kind, link) in [
        (
            "bandcamp",
            Album,
            "memoriarecords.bandcamp.com/album/digi-catalog-10",
        ),
        (
            "netease_cloud_music",
            Artist,
            "music.163.com/artist?id=6452",
        ),
    ] {
        let service = registered(&registry, provider);
        let url = Url::parse(&format!("https://{link}")).unwrap();
        let mut item = service.catalog_link(&url).unwrap();
        assert_eq!(item.kind, kind);
        assert!(!item.id.is_empty());
        let tagged = Url::parse(&format!("{url}#tag")).unwrap();
        assert_eq!(service.catalog_link(&tagged).unwrap(), item);
        assert!(registry.track_link(url.as_str()).is_err());
        let bad = Url::parse(&format!("https://bad@{link}")).unwrap();
        assert!(service.catalog_link(&bad).is_none());
        assert_eq!(
            registry.catalog_link(url.as_str()).is_some(),
            service.capabilities().playback
        );
        item.id = "https://other.invalid/private".into();
        assert!(service.browse(item).await.is_err());
    }
    let service = registry.get("bandcamp").unwrap();
    let item = CatalogItem {
        kind: Artist,
        id: "artist/album/title".into(),
        title: String::new(),
        subtitle: String::new(),
    };
    assert!(service.browse(item).await.is_err());
    assert!(
        service
            .search_catalog(Album, "https://example.org".into(), 0, 10)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn public_collections_reject_injected_paths_and_other_domains() {
    let (_temp, registry) = registry();
    for (provider, link) in [
        ("audiomack", "audiomack.com/doskywrld/album/becoming-a-star"),
        ("netease_cloud_music", "music.163.com/playlist?id=3778678"),
        (
            "jiosaavn",
            "www.jiosaavn.com/album/tu-mil-jaaye-from-king/gvlYlSBDPOc_",
        ),
    ] {
        let raw = format!("https://{link}");
        let p = registered(&registry, provider);
        let key = p.playlist_link(&Url::parse(&raw).unwrap()).unwrap();
        assert_eq!(
            registry.playlist_link(&raw).is_some(),
            p.capabilities().playback
        );
        assert!(registry.track_link(&raw).is_err());
        let (host, path) = link.split_once('/').unwrap();
        let bad = Url::parse(&format!("https://{host}.invalid/{path}")).unwrap();
        assert!(p.playlist_link(&bad).is_none());
        for bad in [
            format!("{key}#tag"),
            "../wrong".into(),
            "https://example.org".into(),
        ] {
            assert!(p.playlist(bad).await.is_err());
        }
    }
}

#[tokio::test]
async fn every_service_supports_stable_links_and_rejects_forged_bookmarks() {
    let (_temp, registry) = registry();
    for &(id, link) in LINKS {
        let provider = registered(&registry, id);
        let parse = |raw: &str| provider.track_link(&Url::parse(raw).unwrap()).unwrap();
        let raw = format!("https://{link}");
        let sep = if raw.contains('?') { "&" } else { "?" };
        let track = parse(&raw).unwrap();
        let tagged = format!("{raw}{sep}utm_source=tracking#private");
        assert_eq!(parse(&tagged).unwrap(), track, "{id}");
        assert!(!track.source_id.contains("tracking"));
        assert!(!track.source_id.contains('#'));
        if provider.capabilities().playback {
            assert_eq!(registry.track_link(&raw).unwrap(), track);
        } else {
            assert!(provider.sources(track.clone()).await.is_err());
        }
        assert_eq!(track.provider, id);
        assert_eq!(track.id, format!("{id}:{}", track.source_id));
        assert_eq!(provider.bookmark(&track), track);
        assert!(!track.title.is_empty());
        assert!(!provider.capabilities().external_link);
        let (domain, path) = link.split_once('/').unwrap();
        for bad in [
            format!("https://{domain}.invalid/{path}"),
            format!("https://name@{link}"),
            format!("https://{domain}:444/{path}"),
            format!("https://{domain}/%2f{path}"),
            format!("http://{link}"),
        ] {
            assert!(parse(&bad).is_none(), "{bad}");
            assert!(registry.track_link(&bad).is_err(), "{bad}");
        }
        let mut forged = track;
        forged.source_id = "https://unrelated.example/file".into();
        assert!(provider.sources(forged.clone()).await.is_err());
        assert!(provider.open_original(forged).await.is_err());
        assert!(
            provider
                .metadata("https://127.0.0.1/".into())
                .await
                .is_err()
        );
        assert!(provider.search(raw, 0, 10).await.is_err());
    }
}

#[test]
fn promodj_can_queue_a_download_without_storing_a_location() {
    let (_temp, registry) = registry();
    let p = registry.get("promodj").unwrap();
    assert!(p.capabilities().download);
    let track = registry
        .track_link("https://promodj.com/band/tracks/777/Hello?play=1")
        .unwrap();
    assert_eq!(track.source_id, "band:tracks:777:Hello");
    assert!(crate::downloads::Download::temporary(p.bookmark(&track)).is_ok());
}

#[test]
fn artwork_accepts_only_public_identifiers() {
    let (_temp, registry) = registry();
    let jamendo = registry.get("jamendo").unwrap();
    let base = "https://usercontent.jamendo.com/?type=album&id=215190&width=300&trackid=1337174";
    let allowed = |s: &str| jamendo.allows_artwork(&reqwest::Url::parse(s).unwrap());
    assert!(allowed(base));
    for tail in ["&token=value", "&id=7", "&width=9999", "#fragment"] {
        assert!(!allowed(&format!("{base}{tail}")));
    }
    let deezer = registered(&registry, "deezer");
    let art = "https://cdn-images.dzcdn.net/images/cover/abc/300x300.jpg";
    assert!(deezer.allows_artwork(&reqwest::Url::parse(art).unwrap()));
    let tagged = reqwest::Url::parse(&format!("{art}?sig=value")).unwrap();
    assert!(!deezer.allows_artwork(&tagged));
}
