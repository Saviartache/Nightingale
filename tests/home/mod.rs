use super::discover;
use crate::core::Track;
use crate::database::Database;
use crate::plugins::providers::{Call, MusicProvider, ProviderCapabilities, ProviderRegistry};
use crate::storage::Storage;
use std::sync::{Arc, Mutex};

struct Service {
    id: &'static str,
    calls: Arc<Mutex<Vec<String>>>,
    songs: Result<Vec<Track>, String>,
}

impl MusicProvider for Service {
    fn id(&self) -> &'static str {
        self.id
    }

    fn name(&self) -> &'static str {
        self.id
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            playback: true,
            search: true,
            ..Default::default()
        }
    }

    fn search(&self, artist: String, offset: usize, limit: usize) -> Call<'_, Vec<Track>> {
        self.calls.lock().unwrap().push(artist);
        assert!(limit <= 20);
        Box::pin(async move {
            self.songs
                .as_ref()
                .map(|tracks| tracks.iter().skip(offset).take(limit).cloned().collect())
                .map_err(Clone::clone)
        })
    }
}

fn song(id: &str, artist: &str) -> Track {
    Track {
        id: format!("music:{id}"),
        source_id: id.into(),
        provider: "music".into(),
        artist: artist.into(),
        title: id.into(),
        ..Track::default()
    }
}

fn database() -> (tempfile::TempDir, Storage, Database) {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let db = Database::open(&storage).unwrap();
    (temp, storage, db)
}

fn service(songs: Vec<Track>) -> (ProviderRegistry, Arc<Mutex<Vec<String>>>) {
    let calls = Arc::default();
    let mut providers = ProviderRegistry::default();
    providers
        .register(Service {
            id: "music",
            calls: Arc::clone(&calls),
            songs: Ok(songs),
        })
        .unwrap();
    (providers, calls)
}

#[tokio::test]
async fn counts_events_per_artist_and_forgets_history_when_cleared() {
    let (_temp, _, db) = database();
    let next = song("Next", "Север");
    let (providers, calls) = service(vec![next.clone(), song("Other", "Случайный")]);
    db.record_playback(song("Skip", "Случайный")).await.unwrap();
    for _ in 0..9 {
        db.record_playback(song("Old", "СЕВЕР - Topic"))
            .await
            .unwrap();
    }
    assert!(discover(&db, &providers).await.unwrap().is_empty());
    assert!(calls.lock().unwrap().is_empty());
    db.record_playback(song("Older", "Север, Юг"))
        .await
        .unwrap();
    assert_eq!(
        discover(&db, &providers).await.unwrap(),
        std::slice::from_ref(&next)
    );
    assert_eq!(calls.lock().unwrap().len(), 1);
    db.record_playback(next).await.unwrap();
    assert!(discover(&db, &providers).await.unwrap().is_empty());
    db.clear_history().await.unwrap();
    calls.lock().unwrap().clear();
    assert!(discover(&db, &providers).await.unwrap().is_empty());
    assert!(calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn prioritizes_saved_artists_over_history_without_counting_playlist_duplicates() {
    let (_temp, storage, db) = database();
    let playlist = song("A", "First");
    for list in ["Mix", "More"] {
        db.import_playlist(list.into(), vec![playlist.clone()])
            .await
            .unwrap();
    }
    let mut favorite = song("B", "Second");
    favorite.favorite = true;
    db.upsert(favorite.clone()).await.unwrap();
    let mut download = song("C", "Third");
    let path = format!("music/{}.mp3", "0".repeat(64));
    storage.ensure_dir("music").unwrap();
    std::fs::write(storage.resolve(&path).unwrap(), b"audio").unwrap();
    download.local_path = Some(path);
    db.upsert(download).await.unwrap();
    for _ in 0..25 {
        db.record_playback(song("D", "Fourth")).await.unwrap();
    }
    let (providers, calls) = service(vec![
        playlist,
        favorite,
        song("C", "Third"),
        song("D", "Fourth"),
        song("E", "Fourth"),
        song("F", "Second"),
        song("G", "Third"),
        song("H", "First"),
    ]);
    let found = discover(&db, &providers).await.unwrap();
    assert_eq!(calls.lock().unwrap().len(), 4);
    assert_eq!(found.len(), 4);
    assert_eq!(found[3], song("E", "Fourth"));
    for expected in [song("F", "Second"), song("G", "Third"), song("H", "First")] {
        assert!(found[..3].contains(&expected));
    }
}

#[tokio::test]
async fn rejects_unsafe_queries_unrelated_artists_and_cross_service_repeats() {
    let (_temp, _, db) = database();
    let mut old = song("Old", "Лето");
    old.provider = "elsewhere".into();
    old.id = "elsewhere:1".into();
    db.import_playlist(
        "Mix".into(),
        vec![
            old,
            song("link", "https://example.org/private"),
            song("file", "/Users/name/Music"),
            song("address", "user@example.org"),
            song("placeholder", "Unknown Artist"),
        ],
    )
    .await
    .unwrap();
    let mut wrong = song("Foreign", "Лето");
    wrong.provider = "other".into();
    let mut forged = song("Local", "Лето");
    forged.local_path = Some("music/audio.mp3".into());
    let duet = song("New", "Друг, Лето");
    let (mut providers, calls) = service(vec![
        wrong,
        forged,
        song("Лето — OLD (Official Audio)", "Label"),
        song("Another", "НеЛето"),
        duet.clone(),
        song("Лето & Друг - New", "Label"),
    ]);
    providers
        .register(Service {
            id: "off",
            calls: Arc::clone(&calls),
            songs: Err("disabled".into()),
        })
        .unwrap();
    providers.apply_disabled(&["off".into()].into());
    assert_eq!(discover(&db, &providers).await.unwrap(), [duet]);
    assert_eq!(*calls.lock().unwrap(), ["Лето"]);
}

#[tokio::test]
async fn goes_beyond_the_known_first_page_of_a_favorite_artist() {
    let (_temp, _, db) = database();
    let tracks: Vec<_> = (0..21).map(|id| song(&id.to_string(), "Лето")).collect();
    db.import_playlist("Mix".into(), tracks[..20].to_vec())
        .await
        .unwrap();
    let (providers, calls) = service(tracks);
    assert_eq!(
        discover(&db, &providers).await.unwrap(),
        [song("20", "Лето")]
    );
    assert_eq!(calls.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn a_duet_found_from_two_artists_and_services_appears_once() {
    let (_temp, _, db) = database();
    let mut old = song("old", "Лето");
    old.id = "other:old".into();
    old.provider = "other".into();
    db.import_playlist("Mix".into(), vec![old, song("other", "Зима")])
        .await
        .unwrap();
    let (mut providers, calls) = service(vec![song("Свет", "Зима, Лето")]);
    let mut duet = song("Лето feat. Зима — Свет", "Label");
    duet.provider = "other".into();
    duet.id = "other:duet".into();
    providers
        .register(Service {
            id: "other",
            calls,
            songs: Ok(vec![duet]),
        })
        .unwrap();
    assert_eq!(discover(&db, &providers).await.unwrap().len(), 1);
}

#[tokio::test]
async fn unavailable_source_falls_back_to_an_enabled_service() {
    let (_temp, _, db) = database();
    db.import_playlist("Mix".into(), vec![song("old", "City")])
        .await
        .unwrap();
    let mut providers = ProviderRegistry::default();
    providers
        .register(Service {
            id: "music",
            calls: Arc::default(),
            songs: Err("offline".into()),
        })
        .unwrap();
    assert!(discover(&db, &providers).await.is_err());
    let mut next = song("new", "City");
    next.provider = "other".into();
    next.id = "other:new".into();
    providers
        .register(Service {
            id: "other",
            calls: Arc::default(),
            songs: Ok(vec![next.clone()]),
        })
        .unwrap();
    assert_eq!(discover(&db, &providers).await.unwrap(), [next]);
}

#[tokio::test]
async fn large_libraries_rotate_artists_without_unbounded_network_requests() {
    let (_temp, _, db) = database();
    let songs = (0..10_000)
        .map(|index| song(&format!("Song {index}"), &format!("Band {}", index % 500)))
        .collect();
    db.import_playlist("Library".into(), songs).await.unwrap();
    let start = std::time::Instant::now();
    let profile = db.listening_profile().await.unwrap();
    let today = super::select(&profile, 0);
    let tomorrow = super::select(&profile, 1);
    eprintln!(
        "Home profile for 10,000 saved tracks: {:?}",
        start.elapsed()
    );
    assert_eq!(today.len(), 8);
    assert_eq!(today[0].0, tomorrow[0].0);
    assert_ne!(today[7].0, tomorrow[7].0);
    let (providers, calls) = service(Vec::new());
    assert!(discover(&db, &providers).await.unwrap().is_empty());
    assert_eq!(calls.lock().unwrap().len(), 8);
}
