use super::{Database, Page, ProviderRegistry, Storage, Track, fetch, lookup, remote};
use crate::plugins::providers::{Call, MusicProvider, ProviderCapabilities};

struct Service(&'static str);

impl Service {
    fn track(&self, id: &str) -> Track {
        Track {
            id: format!("{}:{id}", self.0),
            provider: self.0.into(),
            source_id: id.into(),
            title: id.into(),
            ..Track::default()
        }
    }
}

impl MusicProvider for Service {
    fn id(&self) -> &'static str {
        self.0
    }

    fn name(&self) -> &'static str {
        self.0
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            account: true,
            favorites: true,
            recommendations: true,
            playlists: true,
            search: true,
            metadata: true,
            ..Default::default()
        }
    }

    fn recommendations(&self) -> Call<'_, Vec<Track>> {
        Box::pin(async { Ok(vec![self.track("featured")]) })
    }

    fn favorites(&self) -> Call<'_, Vec<Track>> {
        Box::pin(async { Ok(vec![self.track("liked")]) })
    }

    fn playlists(&self) -> Call<'_, Vec<(String, String)>> {
        Box::pin(async { Ok(vec![("account-id".into(), "Online".into())]) })
    }

    fn playlist(&self, id: String) -> Call<'_, Vec<Track>> {
        Box::pin(async move { Ok(vec![self.track(&id), self.track(&id)]) })
    }

    fn search(&self, query: String, _: usize, _: usize) -> Call<'_, Vec<Track>> {
        Box::pin(async move {
            assert_eq!(query, "song", "URLs must not reach text search");
            Ok(vec![self.track(&query)])
        })
    }

    fn metadata(&self, _: String) -> Call<'_, Track> {
        Box::pin(async { Ok(self.track("different")) })
    }
}

#[tokio::test]
async fn browsing_account_music_keeps_personal_playlists_and_favorites_empty() {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let db = Database::open(&storage).unwrap();
    let mut plugins = ProviderRegistry::default();
    plugins.register(Service("test")).unwrap();
    let load = |page| fetch(db.clone(), plugins.clone(), page, 0);
    let lists = load(Page::AccountLists("test")).await.unwrap();
    assert_eq!(lists.online_lists, [("account-id".into(), "Online".into())]);
    assert!(lists.playlists.is_empty());
    let likes = load(Page::AccountLikes("test")).await.unwrap();
    assert_eq!(likes.tracks, [Service("test").track("liked")]);
    assert!(load(Page::Library).await.unwrap().playlists.is_empty());
    assert!(load(Page::Favorites).await.unwrap().tracks.is_empty());
}

#[tokio::test]
async fn catalog_routes_by_service_id_and_preserves_playlist_repeats() {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let db = Database::open(&storage).unwrap();
    let mut plugins = ProviderRegistry::default();
    plugins.register(Service("second")).unwrap();
    plugins.register(Service("first")).unwrap();
    let page = Page::Service("second");
    let results = fetch(db.clone(), plugins.clone(), page, 0).await.unwrap();
    assert_eq!(results.tracks, [Service("second").track("featured")]);
    let page = Page::PublicPlaylist("first", "list".into());
    let results = fetch(db.clone(), plugins.clone(), page, 0).await.unwrap();
    let entry = Service("first").track("list");
    assert_eq!(results.tracks, [entry.clone(), entry]);
    let songs = remote(db.clone(), plugins.clone(), "song".into(), 0)
        .await
        .unwrap();
    assert_eq!(
        songs,
        [
            Service("first").track("song"),
            Service("second").track("song")
        ]
    );
    let url = "https://unknown.example/track?key=private".into();
    assert!(remote(db, plugins, url, 0).await.unwrap().is_empty());
}

#[tokio::test]
async fn disabled_provider_is_filtered_from_saved_and_remote_search() {
    use crate::plugins::providers::LocalLibraryProvider;
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let db = Database::open(&storage).unwrap();
    let mut plugins = ProviderRegistry::default();
    plugins
        .register(LocalLibraryProvider::new(db.clone()))
        .unwrap();
    plugins.register(Service("first")).unwrap();
    plugins.register(Service("second")).unwrap();
    let song = Service("first").track("song");
    db.upsert(song.clone()).await.unwrap();
    plugins.apply_disabled(&["first".into(), "local".into()].into());
    let search = Page::Search("song".into());
    let result = fetch(db.clone(), plugins.clone(), search.clone(), 0)
        .await
        .unwrap();
    assert!(result.tracks.is_empty());
    let songs = remote(db.clone(), plugins.clone(), "song".into(), 0)
        .await
        .unwrap();
    assert_eq!(songs, [Service("second").track("song")]);
    plugins.apply_disabled(&Default::default());
    assert_eq!(fetch(db, plugins, search, 0).await.unwrap().tracks, [song]);
}

#[tokio::test]
async fn hidden_tracks_do_not_consume_home_or_search_pages() {
    use crate::plugins::providers::LocalLibraryProvider;
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let db = Database::open(&storage).unwrap();
    let mut plugins = ProviderRegistry::default();
    plugins
        .register(LocalLibraryProvider::new(db.clone()))
        .unwrap();
    plugins.register(Service("off")).unwrap();
    plugins.register(Service("on")).unwrap();
    plugins.apply_disabled(&["off".into()].into());
    let mut tracks: Vec<_> = (0..200)
        .map(|i| Service("on").track(&format!("song z{i:03}")))
        .collect();
    let mut saved = Service("off").track("song b");
    let path = format!("music/{}.wav", "0".repeat(64));
    std::fs::write(storage.resolve(&path).unwrap(), b"audio").unwrap();
    saved.local_path = Some(path);
    tracks.push(saved.clone());
    // Both alphabetical order and descending FTS rowid put these hidden tracks first.
    tracks.extend((0..201).map(|i| Service("off").track(&format!("song a{i:03}"))));
    db.import_playlist("songs".into(), tracks).await.unwrap();

    let lists = fetch(db.clone(), plugins.clone(), Page::Library, 0)
        .await
        .unwrap();
    assert!(lists.tracks.is_empty());
    assert_eq!(lists.playlists.len(), 1);
    assert_eq!(lists.playlists[0].1, "songs");
    for page in [Page::Home, Page::Search("song".into())] {
        let first = fetch(db.clone(), plugins.clone(), page.clone(), 0)
            .await
            .unwrap();
        assert_eq!(first.tracks.len(), 200);
        assert_eq!(first.tracks[0], saved);
        assert!(first.more);
        let next = fetch(db.clone(), plugins.clone(), page, first.local_count)
            .await
            .unwrap();
        assert_eq!(next.tracks.len(), 1);
        assert_eq!(next.tracks[0].provider, "on");
        assert!(!first.tracks.contains(&next.tracks[0]));
        assert!(!next.more);
    }
}

#[tokio::test]
async fn metadata_cannot_replace_the_linked_track_or_user_edits() {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let db = Database::open(&storage).unwrap();
    let mut plugins = ProviderRegistry::default();
    plugins.register(Service("test")).unwrap();
    let link = Service("test").track("song");
    assert!(lookup(&db, &plugins, link.clone()).await.is_err());
    let mut edited = link.clone();
    edited.title = "My title".into();
    db.upsert(edited.clone()).await.unwrap();
    assert_eq!(lookup(&db, &plugins, link).await.unwrap(), edited);
}
