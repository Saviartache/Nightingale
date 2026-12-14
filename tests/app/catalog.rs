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
    let songs = remote(db.clone(), plugins.clone(), "song".into())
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
    assert!(remote(db, plugins, url).await.unwrap().is_empty());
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
