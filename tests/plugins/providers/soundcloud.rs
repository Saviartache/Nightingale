use super::{MusicProvider, SoundCloudProvider, links, page::Page};
use crate::core::Track;
use reqwest::Url;
use serde_json::{Value, json};

const SONG: &str = "soundcloud:tracks:293";
const OTHER: &str = "soundcloud:tracks:294";
const USER: &str = "soundcloud:users:183";
const SET: &str = "soundcloud:playlists:18";
const CHART: &str = "soundcloud:system-playlists:trending-by-genre:all-genres";

fn provider() -> SoundCloudProvider {
    SoundCloudProvider::new(crate::network::client().unwrap())
}

fn song(urn: &str, path: &str) -> Value {
    json!({ "data": {
        "kind": "track", "urn": urn, "user": USER, "title": "Flickermood",
        "permalink_url": format!("https://soundcloud.com/forss/{path}"),
        "public": true, "sharing": "public", "full_duration": 213886, "duration": 30000,
        "artwork_url": "https://i1.sndcdn.com/artworks-123-ab-large.jpg",
        "publisher_metadata": { "album_title": "Soulhack" }
    } })
}

fn entities() -> Value {
    json!({
        "tracks": { (SONG): song(SONG, "flickermood"), (OTHER): song(OTHER, "using-splashes") },
        "users": { (USER): { "data": { "username": "Forss" } } },
        "searchResultsCollections": { "sounds:Forss": { "data": { "collection": [
            { "id": OTHER, "schema": "track" }, { "id": SONG, "schema": "track" }
        ] } } },
        "playlists": { (SET): { "data": {
            "kind": "playlist", "urn": SET, "permalink_url": "https://soundcloud.com/forss/sets/soulhack",
            "public": true, "sharing": "public", "track_count": 3, "tracks": [SONG, OTHER, SONG]
        } } },
        "systemPlaylists": { (CHART): { "data": {
            "kind": "system-playlist", "urn": CHART, "is_public": true,
            "collection": [SONG, OTHER], "tracks": [SONG, OTHER, "soundcloud:tracks:295"]
        } } }
    })
}

fn page(entities: Value) -> Page {
    let data = json!({ "props": { "pageProps": {
        "trackUrn": SONG, "playlistUrn": SET, "systemPlaylistUrn": CHART, "userUrn": USER,
        "initialStoreState": { "entities": entities }
    } } });
    Page::parse(&format!(
        r#"<script id="__NEXT_DATA__" type="application/json">{data}</script>"#
    ))
    .unwrap()
}

#[test]
fn links_drop_tracking_and_reject_private_paths_and_non_tracks() {
    let provider = provider();
    let link = |raw| provider.track_link(&Url::parse(raw).unwrap()).unwrap();
    let url = "https://m.soundcloud.com/forss/flickermood/?in=other&si=tracking#t=0:03";
    let track = link(url).unwrap();
    assert_eq!(track.id, "soundcloud:forss/flickermood");
    let set = Url::parse("https://soundcloud.com/forss/sets/soulhack?utm_source=app").unwrap();
    assert_eq!(
        provider.playlist_link(&set).as_deref(),
        Some("forss/sets/soulhack")
    );
    assert!(link(set.as_str()).is_none());
    for raw in [
        "https://soundcloud.com.evil.example/forss/flickermood",
        "http://soundcloud.com/forss/flickermood",
        "https://user@soundcloud.com/forss/flickermood",
        "https://soundcloud.com:8080/forss/flickermood",
        "https://soundcloud.com/forss/flickermood/s-private",
        "https://soundcloud.com/forss/sets/soulhack/s-private",
        "https://soundcloud.com/forss/a%2Fb",
        "https://soundcloud.com/search/sounds",
        "https://soundcloud.com/forss/sets",
        "https://soundcloud.com/forss/likes",
        "https://soundcloud.com/forss",
    ] {
        assert!(link(raw).is_none(), "{raw}");
        assert!(provider.playlist_link(&Url::parse(raw).unwrap()).is_none());
    }
}

#[test]
fn maps_metadata_for_the_requested_track_only() {
    let page = page(entities());
    let track = page.metadata("forss/flickermood").unwrap();
    assert_eq!(track.artist, "Forss");
    assert_eq!(track.album, "Soulhack");
    assert_eq!(track.duration_ms, 213886);
    assert_eq!(track.id, "soundcloud:forss/flickermood");
    assert_eq!(
        track.artwork.as_deref(),
        Some("https://i1.sndcdn.com/artworks-123-ab-t500x500.jpg")
    );
    assert!(page.metadata("forss/using-splashes").is_err());
    assert!(Page::parse("<script>not a SoundCloud page</script>").is_err());
}

#[test]
fn search_uses_ranked_ids_and_only_the_requested_window() {
    let page = page(entities());
    let found = page.search("Forss", 0, 1).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].source_id, "forss/using-splashes");
    let next = page.search("Forss", 1, usize::MAX).unwrap();
    assert_eq!(next.len(), 1);
    assert_eq!(next[0].source_id, "forss/flickermood");
    assert!(page.search("unrelated", 0, 1).is_err());
    assert_eq!(
        page.trending().unwrap(),
        [next[0].clone(), found[0].clone()]
    );
}

#[test]
fn missing_search_entities_do_not_hide_the_rest_of_a_page() {
    let mut data = entities();
    data["tracks"][OTHER]["data"] = Value::Null;
    let results = page(data).search("Forss", 0, 10).unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].source_id, "forss/flickermood");
}

#[test]
fn restricted_sounds_are_not_offered_as_playable_results() {
    for (field, value) in [
        ("policy", json!("SNIP")),
        ("policy", json!("BLOCK")),
        ("streamable", json!(false)),
        ("state", json!("processing")),
    ] {
        let mut data = entities();
        data["tracks"][OTHER]["data"][field] = value;
        let page = page(data);
        let results = page.search("Forss", 0, 10).unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].source_id, "forss/flickermood");
        assert_eq!(page.trending().unwrap(), results);
        assert_eq!(page.playlist("forss/sets/soulhack").unwrap().len(), 3);
    }
}

#[test]
fn artist_and_album_pages_use_canonical_identifiers() {
    use super::CatalogKind;
    let mut data = entities();
    data["users"][USER]["data"]["urn"] = json!(USER);
    data["users"][USER]["data"]["permalink_url"] = json!("https://soundcloud.com/forss");
    data["playlists"][SET]["data"]["user"] = json!(USER);
    data["playlists"][SET]["data"]["title"] = json!("Soulhack");
    data["playlists"][SET]["data"]["release_date"] = json!("2003-02-24T00:00:00Z");
    data["albumsCollections"] = json!({ (USER): {"data":{"collection":[SET]}} });
    data["tracksCollections"] = json!({ (USER): {"data":{"collection":[OTHER, SONG]}} });
    data["searchResultsCollections"]["people:Forss"] =
        json!({"data":{"collection":[{"id":USER,"schema":"user"}]}});
    let page = page(data);
    let results = page
        .items("people:Forss", CatalogKind::Artist, 0, 10)
        .unwrap();
    assert_eq!(results[0].id, "forss");
    let artist = page.artist(&results[0].id).unwrap();
    assert_eq!(artist.tracks.len(), 2);
    assert_eq!(artist.items[0].title, "Soulhack");
    let album = page.album(&artist.items[0].id).unwrap();
    assert_eq!(artist.items[0].year, Some(2003));
    assert_eq!(album.subtitle, "Forss · 2003");
    assert_eq!(album.tracks.len(), 3);
    assert!(page.album("forss/sets/fake").is_err());
    assert!(page.artist("other").is_err());
    let profile = Url::parse("https://soundcloud.com/forss/albums?si=tracking").unwrap();
    assert_eq!(provider().catalog_link(&profile).unwrap().id, "forss");
}

#[test]
fn album_keeps_individual_png_artwork_and_fills_only_missing_covers() {
    let id = "forss/sets/soulhack";
    let mut data = entities();
    let set = &mut data["playlists"][SET]["data"];
    set["user"] = USER.into();
    set["title"] = "Soulhack".into();
    set["is_album"] = true.into();
    set["artwork_url"] = "https://i1.sndcdn.com/artworks-album-large.jpg".into();
    data["tracks"][SONG]["data"]["artwork_url"] =
        "https://i1.sndcdn.com/artworks-Q4vaQRwgyChfs7Gy-zNc3UA-large.png".into();
    data["tracks"][OTHER]["data"]["artwork_url"] = Value::Null;
    let page = page(data);
    let album = page.album(id).unwrap();
    let individual = "https://i1.sndcdn.com/artworks-Q4vaQRwgyChfs7Gy-zNc3UA-t500x500.png";
    assert_eq!(album.tracks[0].artwork.as_deref(), Some(individual));
    assert!(provider().allows_artwork(&Url::parse(individual).unwrap()));
    assert_eq!(
        album.tracks[1].artwork.as_deref(),
        Some("https://i1.sndcdn.com/artworks-album-t500x500.jpg")
    );
    assert_eq!(album.tracks, page.playlist(id).unwrap());
    assert_eq!(album.tracks[0], album.tracks[2]);
}

#[test]
fn only_trusted_album_images_can_replace_missing_covers() {
    for (album, url) in [
        (false, "https://i1.sndcdn.com/artworks-mix-large.png"),
        (true, "https://example.org/artworks-cover-large.png"),
    ] {
        let mut data = entities();
        let set = &mut data["playlists"][SET]["data"];
        set["is_album"] = album.into();
        set["artwork_url"] = url.into();
        data["tracks"][OTHER]["data"]["artwork_url"] = Value::Null;
        let tracks = page(data).playlist("forss/sets/soulhack").unwrap();
        assert!(tracks[1].artwork.is_none());
    }
}

#[test]
fn sets_preserve_repeats_and_reject_missing_or_private_records() {
    let id = "forss/sets/soulhack";
    let tracks = page(entities()).playlist(id).unwrap();
    assert_eq!(tracks.len(), 3);
    assert_eq!(tracks[0], tracks[2]);
    assert_ne!(tracks[0], tracks[1]);
    assert!(page(entities()).playlist("forss/sets/other").is_err());
    let mut data = entities();
    data["playlists"][SET]["data"]["track_count"] = 4.into();
    assert!(page(data).playlist(id).is_err());
    let mut data = entities();
    data["tracks"][OTHER]["data"]["sharing"] = "private".into();
    assert!(page(data).playlist(id).is_err());
    let mut data = entities();
    data["tracks"][OTHER]["data"]["urn"] = SONG.into();
    assert!(page(data).playlist(id).is_err());
}

#[test]
fn incomplete_set_is_never_imported_as_a_shorter_playlist() {
    let mut data = entities();
    let set = &mut data["playlists"][SET]["data"];
    set["track_count"] = 21.into();
    set["tracks"] = json!(vec![SONG; 21]);
    let error = page(data).playlist("forss/sets/soulhack").unwrap_err();
    assert!(error.contains("20"));
}

#[test]
fn rejects_untrusted_cover_urls() {
    for raw in [
        "https://noti1.sndcdn.com/artworks-123-ab-large.jpg",
        "https://i1.sndcdn.com/artworks-123-ab-large.jpg?private=1",
        "https://i1.sndcdn.com/artworks-123-ab-large.png?private=1",
        "https://i1.sndcdn.com/artworks-123-ab-large.jpg.png",
        "https://i1.sndcdn.com/artworks-123-ab-large.svg",
        "https://i1.sndcdn.com/other.jpg",
        "http://i1.sndcdn.com/artworks-123-ab-large.jpg",
    ] {
        assert!(!links::artwork(&Url::parse(raw).unwrap()));
    }
}

#[tokio::test]
async fn refuses_forged_ids_and_unsupported_actions_before_io() {
    let provider = provider();
    let caps = provider.capabilities();
    assert!(caps.search && caps.recommendations && caps.metadata && caps.playlists);
    assert!(caps.external_link && caps.playback && !caps.download);
    assert!(caps.temporary_urls && caps.filtering);
    assert!(
        provider
            .metadata("soundcloud:../other".into())
            .await
            .is_err()
    );
    assert!(provider.playlist("x/sets/a?secret".into()).await.is_err());
    assert!(
        provider
            .search("https://example.org".into(), 0, 1)
            .await
            .is_err()
    );
    assert!(
        provider
            .search("query".into(), 10, 10)
            .await
            .unwrap()
            .is_empty()
    );
    let track = Track {
        provider: "soundcloud".into(),
        source_id: "forss/flickermood".into(),
        id: "soundcloud:forss/other".into(),
        ..Default::default()
    };
    assert!(provider.open_original(track.clone()).await.is_err());
    assert!(provider.sources(track.clone()).await.is_err());
    assert!(provider.downloads(track).await.is_err());
}
