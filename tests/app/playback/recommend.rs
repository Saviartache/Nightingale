use super::*;
use crate::plugins::providers::{Call, MusicProvider, ProviderCapabilities};
use crate::storage::Storage;
use std::sync::Mutex;

struct Service {
    id: &'static str,
    calls: Arc<Mutex<Vec<String>>>,
    results: Result<Vec<Track>, String>,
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

    fn search(&self, query: String, offset: usize, limit: usize) -> Call<'_, Vec<Track>> {
        assert!(limit <= 20);
        self.calls.lock().unwrap().push(query);
        Box::pin(async move {
            self.results
                .as_ref()
                .map(|tracks| tracks.iter().skip(offset).take(limit).cloned().collect())
                .map_err(Clone::clone)
        })
    }
}

fn song(id: usize, artist: &str) -> Track {
    Track {
        id: format!("test:{id}"),
        source_id: id.to_string(),
        provider: "test".into(),
        title: format!("Трек {id}"),
        artist: artist.into(),
        ..Track::default()
    }
}

fn database() -> (tempfile::TempDir, Database) {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    (temp, Database::open(&storage).unwrap())
}

fn registry(results: Result<Vec<Track>, String>) -> (ProviderRegistry, Arc<Mutex<Vec<String>>>) {
    let calls = Arc::default();
    let mut providers = ProviderRegistry::default();
    providers
        .register(Service {
            id: "test",
            calls: Arc::clone(&calls),
            results,
        })
        .unwrap();
    (providers, calls)
}

#[tokio::test]
async fn ranks_playable_saved_music_by_shuffle_tail_then_favorites_and_never_uses_history() {
    let (_temp, db) = database();
    let (providers, calls) = registry(Err("offline".into()));
    let mut favorite = song(3, "Север");
    favorite.favorite = true;
    db.upsert(favorite.clone()).await.unwrap();
    let mut hidden = song(4, "Лето");
    hidden.provider = "missing".into();
    let related = song(5, "Лето");
    let other = song(6, "Осень");
    db.import_playlist("A".into(), vec![related.clone(), hidden, other.clone()])
        .await
        .unwrap();
    db.record_playback(song(7, "Лето")).await.unwrap();
    let mut queue = Queue::restore(vec![song(1, "Лето"), song(2, "Весна")], 0);
    assert!(queue.restore_order(vec![1, 0]));
    let found = find(db, providers, Seed::new(&queue), false).await.unwrap();
    assert_eq!(found, [related, favorite, other]);
    assert!(calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn finds_older_collaborations_without_sending_queries_if_saved_songs_fill_a_batch() {
    let (_temp, db) = database();
    let (providers, calls) = registry(Err("offline".into()));
    let mut tracks: Vec<_> = (0..BATCH).map(|i| song(i, "ЛЕТО & Весна")).collect();
    tracks.extend((30..100).map(|i| song(i, "Осень")));
    db.import_playlist("All".into(), tracks).await.unwrap();
    let queue = Queue::restore(vec![song(100, "лето")], 0);
    let found = find(db, providers, Seed::new(&queue), true).await.unwrap();
    assert_eq!(found.len(), BATCH);
    assert!(found.iter().all(|t| t.artist == "ЛЕТО & Весна"));
    assert!(calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn searches_enabled_services_and_rejects_repeats_wrong_owners_and_unrelated_hits() {
    let (_temp, db) = database();
    let mut repeat = song(2, "ЛЕТО - Topic");
    repeat.title = "Лето — ТРЕК 1".into();
    let mut foreign = song(3, "Лето");
    foreign.provider = "other".into();
    let mut related = song(4, "Издатель");
    related.title = "Лето - Трек 4".into();
    let mut duplicate = song(5, "ЛЕТО");
    duplicate.title = "Трек 4".into();
    let mut forged = song(7, "Лето");
    forged.local_path = Some("music/a.mp3".into());
    let (mut providers, calls) = registry(Ok(vec![
        repeat,
        foreign,
        related.clone(),
        duplicate,
        song(6, "НеЛето"),
        forged,
        song(1, "Лето"),
    ]));
    providers
        .register(Service {
            id: "disabled",
            calls: calls.clone(),
            results: Ok(Vec::new()),
        })
        .unwrap();
    providers.apply_disabled(&["disabled".into()].into());
    let queue = Queue::restore(vec![song(1, "Лето")], 0);
    let found = find(db, providers, Seed::new(&queue), true).await.unwrap();
    assert_eq!(found, [related]);
    assert_eq!(*calls.lock().unwrap(), ["Лето"]);
}

#[tokio::test]
async fn search_suggestions_use_the_search_artists_and_exclude_the_existing_queue() {
    let (_temp, db) = database();
    let mut queue = Queue::restore(vec![song(1, "Зима"), song(2, "Лето")], 0);
    queue.play_search(Queue::restore(vec![song(3, "Лето")], 0), None, false);
    let (providers, calls) = registry(Ok(vec![song(2, "Лето"), song(4, "Лето")]));
    let found = find(db, providers, Seed::new(&queue), true).await.unwrap();
    assert_eq!(found, [song(4, "Лето")]);
    assert_eq!(*calls.lock().unwrap(), ["Лето"]);
}

#[tokio::test]
async fn scoped_recommendations_only_use_the_original_service_and_exclude_both_queues() {
    let (_temp, db) = database();
    let foreign = |id| Track {
        id: format!("other:{id}"),
        provider: "other".into(),
        ..song(id, "Зима")
    };
    let mut queue = Queue::restore(vec![song(1, "Лето"), foreign(2)], 0);
    let context = Queue::restore(vec![song(3, "Лето"), song(4, "Лето")], 1);
    queue.play_from(context, Some("test".into()), false);
    assert!(queue.advance(false));
    assert_eq!(queue.current(), Some(&foreign(2)));
    let saved = song(5, "Лето");
    db.import_playlist(
        "Mix".into(),
        vec![saved.clone(), foreign(6), song(3, "Лето")],
    )
    .await
    .unwrap();
    let online = song(7, "Лето");
    let mut alternative = song(8, "Лето");
    alternative.title = song(4, "Лето").title;
    let (mut providers, calls) = registry(Ok(vec![song(1, "Лето"), alternative, online.clone()]));
    let other_calls = Arc::default();
    providers
        .register(Service {
            id: "other",
            calls: Arc::clone(&other_calls),
            results: Ok(vec![foreign(9)]),
        })
        .unwrap();
    let seed = Seed::new(&queue);
    let found = find(db, providers, seed, true).await.unwrap();
    assert_eq!(found, [saved, online]);
    assert_eq!(*calls.lock().unwrap(), ["Лето"]);
    assert!(other_calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn empty_metadata_falls_back_to_saved_artists_even_when_search_fails() {
    let (_temp, db) = database();
    let (providers, calls) = registry(Err("offline".into()));
    let mut favorite = song(1, "Бьорк");
    favorite.favorite = true;
    db.upsert(favorite.clone()).await.unwrap();
    let queue = Queue::restore(vec![song(0, "")], 0);
    let found = find(db, providers, Seed::new(&queue), true).await.unwrap();
    assert_eq!(found, [favorite]);
    assert_eq!(*calls.lock().unwrap(), ["Бьорк"]);
}

#[tokio::test]
async fn advances_search_when_the_first_page_contains_mostly_queued_songs() {
    let (_temp, db) = database();
    let (providers, calls) = registry(Ok((0..50).map(|i| song(i, "Лето")).collect()));
    let played = (1..=30).map(|i| song(i, "Лето")).collect();
    let queue = Queue::restore(played, 29);
    let found = find(db, providers, Seed::new(&queue), true).await.unwrap();
    assert_eq!(found.len(), BATCH);
    assert_eq!(found[0], song(0, "Лето"));
    assert_eq!(found[1], song(31, "Лето"));
    assert_eq!(calls.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn private_metadata_is_never_submitted_to_text_search() {
    let (_temp, db) = database();
    let (providers, calls) = registry(Ok(Vec::new()));
    for artist in [
        "https://example.net/private?token=hidden",
        "user@example.net",
        "/Users/name/file",
        r"C:\Music\artist",
        "Лето\nХит",
        "Лето\0Хит",
        "unknown artist",
        "",
    ] {
        let queue = Queue::restore(vec![song(1, artist)], 0);
        let found = find(db.clone(), providers.clone(), Seed::new(&queue), true)
            .await
            .unwrap();
        assert!(found.is_empty());
    }
    assert!(calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn names_with_slashes_still_match_local_music_only() {
    let (_temp, db) = database();
    let (providers, calls) = registry(Err("offline".into()));
    let tracks: Vec<_> = (0..20)
        .map(|i| song(i, if i == 0 { "AC/DC" } else { "Весна" }))
        .collect();
    db.import_playlist("All".into(), tracks).await.unwrap();
    let queue = Queue::restore(vec![song(21, "AC/DC")], 0);
    let found = find(db, providers, Seed::new(&queue), true).await.unwrap();
    assert_eq!(found[0], song(0, "AC/DC"));
    assert!(calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn title_credits_can_match_across_channels_and_local_titles_are_never_searches() {
    let (_temp, db) = database();
    let (providers, calls) = registry(Ok(Vec::new()));
    let mut current = song(0, "Канал");
    current.title = "Маяк, Луна — Лето".into();
    let mut related = song(1, "Другой канал");
    related.title = "Луна — Снег".into();
    related.favorite = true;
    db.upsert(related.clone()).await.unwrap();
    let mut other = song(2, "Звёзды");
    other.favorite = true;
    db.upsert(other).await.unwrap();
    let queue = Queue::restore(vec![current], 0);
    let found = find(db.clone(), providers.clone(), Seed::new(&queue), true)
        .await
        .unwrap();
    assert_eq!(found[0], related);
    assert_eq!(*calls.lock().unwrap(), ["Маяк", "Луна"]);
    calls.lock().unwrap().clear();
    let mut local = song(3, "Лёд");
    local.provider = "local".into();
    local.title = "Мои записи — Концерт".into();
    let queue = Queue::restore(vec![local], 0);
    find(db, providers, Seed::new(&queue), true).await.unwrap();
    assert_eq!(*calls.lock().unwrap(), ["Лёд"]);
}

#[tokio::test]
async fn long_queue_keeps_recommendations_bounded_and_finds_saved_songs_beyond_queued_ids() {
    let (_temp, db) = database();
    let (providers, _) = registry(Err("offline".into()));
    let mut songs: Vec<_> = (0..10_010)
        .map(|i| song(i, &format!("Группа {}", i % 200)))
        .collect();
    db.import_playlist("All".into(), songs.clone())
        .await
        .unwrap();
    let queue = Queue::restore(songs.split_off(10), 9_999);
    let start = std::time::Instant::now();
    let seed = Seed::new(&queue);
    let snapshot = start.elapsed();
    let found = find(db, providers, seed, false).await.unwrap();
    eprintln!(
        "10,000 queued songs: snapshot={snapshot:?}, total={:?}",
        start.elapsed()
    );
    assert_eq!(found.len(), BATCH);
    assert_eq!(found[0], songs[9]);
    assert_eq!(found[1], songs[8]);
    assert!(found.iter().all(|t| songs.contains(t)));
}
