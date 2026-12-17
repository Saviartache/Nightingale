#[path = "catalog/discovery.rs"]
mod discovery;
#[path = "catalog/filters.rs"]
mod filters;
#[path = "catalog/home.rs"]
mod home;
#[path = "catalog/pagination.rs"]
mod pagination;
#[path = "catalog/queue.rs"]
mod queue;
#[path = "catalog/quick_access.rs"]
mod quick_access;
#[path = "catalog/services.rs"]
mod services;
#[path = "catalog/smart.rs"]
mod smart;

use super::{
    Bootstrap, Database, Matches, Message, Model, Page, ProviderRegistry, SearchQuery, Storage,
    Track, fetch, lookup, search,
};
use crate::plugins::providers::{Call, MusicProvider, ProviderCapabilities};
use std::sync::Arc;

struct Service(&'static str);

async fn remote(
    db: Database,
    providers: ProviderRegistry,
    query: SearchQuery,
    offset: usize,
) -> Result<Vec<Track>, String> {
    let mut tracks = Vec::new();
    for id in query.services(&providers) {
        let results =
            search::remote(db.clone(), providers.clone(), query.clone(), id, offset).await?;
        let Matches::Tracks(found) = results else {
            panic!("expected songs")
        };
        tracks.extend(found);
    }
    Ok(tracks)
}

impl Service {
    fn playable(model: &mut Model) -> Self {
        model.providers.register(Self("test")).unwrap();
        Self("test")
    }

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
            playback: true,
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

async fn opened_catalog() -> (tempfile::TempDir, Model) {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let boot = Bootstrap::isolated(storage).unwrap();
    let (mut model, _) = Arc::new(boot).start().unwrap();
    let home = fetch(model.db.clone(), model.providers.clone(), Page::Home, 0).await;
    let _ = model.loaded(model.catalog.generation, home);
    let picks = crate::home::discover(&model.db, &model.providers).await;
    let _ = model.home_loaded(model.catalog.generation, picks);
    (temp, model)
}

#[tokio::test]
async fn navigation_replaces_the_page_and_rows_together_only_for_the_latest_request() {
    let (_temp, mut model) = opened_catalog().await;
    let track = Service("test").track("visible");
    model.catalog.tracks = vec![track.clone(); 50];
    model.catalog.first = 18;
    model.catalog.visible = 7;

    let _ = model.update(Message::Navigate(Page::History));
    let previous = model.catalog.generation;
    assert!(model.catalog.page == Page::Home);
    assert_eq!(model.rows()[18], track);
    assert_eq!((model.catalog.first, model.catalog.visible), (18, 7));

    let _ = model.update(Message::Navigate(Page::Favorites));
    let latest = model.catalog.generation;
    let _ = model.update(Message::ShowLoading(previous));
    let _ = model.loaded(previous, Err("obsolete".into()));
    assert!(model.notice.is_none());
    assert!(!model.catalog.show_loading);
    assert!(model.catalog.page == Page::Home);
    assert_eq!(model.rows().len(), 50);

    let results = fetch(
        model.db.clone(),
        model.providers.clone(),
        Page::Favorites,
        0,
    )
    .await;
    let _ = model.loaded(latest, results);
    let _ = model.update(Message::ShowLoading(latest));
    assert!(model.catalog.page == Page::Favorites);
    assert!(!model.catalog.show_loading);
    assert!(model.rows().is_empty());
    assert_eq!((model.catalog.first, model.catalog.visible), (0, 7));
}

#[tokio::test]
async fn refreshing_a_tab_keeps_its_content_and_position_on_failure() {
    let (_temp, mut model) = opened_catalog().await;
    let page = Page::PublicPlaylist("test", "list".into());
    model.catalog.page = page.clone();
    model.catalog.tracks = vec![Service("test").track("song"); 30];
    model.catalog.first = 8;
    let _ = model.update(Message::Navigate(page));
    let _ = model.update(Message::ShowLoading(model.catalog.generation));
    assert_eq!(model.rows().len(), 30);
    let _ = model.loaded(model.catalog.generation, Err("offline".into()));
    assert_eq!(model.catalog.first, 8);
    assert_eq!(model.rows().len(), 30);
    assert_eq!(model.notice, Some((true, "offline".into())));
}

#[tokio::test]
async fn slow_navigation_has_feedback_until_an_immediate_tab_takes_over() {
    let (_temp, mut model) = opened_catalog().await;
    let track = Service("test").track("queued");
    model.player.queue.push(track.clone());

    let _ = model.update(Message::Navigate(Page::Service("test")));
    let ticket = model.catalog.generation;
    assert!(!model.catalog.show_loading);
    let _ = model.update(Message::ShowLoading(ticket));
    assert!(model.catalog.page == Page::Service("test"));
    assert!(model.catalog.show_loading);
    let _ = model.update(Message::Navigate(Page::Favorites));
    assert!(model.catalog.show_loading);
    let _ = model.update(Message::Navigate(Page::Queue));
    let _ = model.loaded(ticket, Err("obsolete".into()));
    assert!(model.catalog.page == Page::Queue);
    assert!(!model.catalog.show_loading);
    assert!(model.notice.is_none());
    assert_eq!(model.rows(), &[track]);
}

#[tokio::test]
async fn browsing_public_music_keeps_personal_playlists_and_favorites_empty() {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let db = Database::open(&storage).unwrap();
    let mut plugins = ProviderRegistry::default();
    plugins.register(Service("test")).unwrap();
    let load = |page| fetch(db.clone(), plugins.clone(), page, 0);
    let list = load(Page::PublicPlaylist("test", "list".into()))
        .await
        .unwrap();
    assert_eq!(list.tracks.len(), 2);
    assert!(list.playlists.is_empty());
    let featured = load(Page::Service("test")).await.unwrap();
    assert_eq!(featured.tracks, [Service("test").track("featured")]);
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
async fn hidden_tracks_do_not_consume_all_tracks_or_search_pages() {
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
    storage.ensure_dir("music").unwrap();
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
    for page in [Page::AllTracks, Page::Search("song".into())] {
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
