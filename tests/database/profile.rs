use std::time::{Duration, Instant};

use super::{Database, Queue, Track, storage};
use crate::database::{ContextCursor, PlaybackAppend};

const SIZE: usize = 10_000;

fn generate(i: usize) -> Track {
    Track {
        id: format!("local:{i}"),
        source_id: i.to_string(),
        provider: "local".into(),
        title: format!("Трек {i:05}"),
        artist: format!("Artist {}", i % 200),
        album: format!("Альбом {}", i / 10),
        duration_ms: 240_000,
        format: "flac".into(),
        ..Track::default()
    }
}

fn report(name: &str, mut times: [Duration; 20]) {
    times.sort_unstable();
    eprintln!("{name} (n=20) median={:?} p95={:?}", times[9], times[18]);
}

#[tokio::test]
async fn profile_large_queue_and_fts() {
    let (_temp, storage) = storage();
    let db = Database::open(&storage).unwrap();
    let tracks = (0..SIZE).map(generate).collect();
    let started = Instant::now();
    db.save_playback(Queue::restore(tracks, 0), 0)
        .await
        .unwrap();
    eprintln!(
        "Initial catalog and queue ({SIZE} rows) {:?}",
        started.elapsed()
    );

    for (term, expected) in [("", 50), ("Тре", 50), ("трек 0999", 10)] {
        let mut times = [Duration::ZERO; 20];
        for elapsed in &mut times {
            let start = Instant::now();
            let page = db.search(term.into(), 0, 50).await.unwrap();
            *elapsed = start.elapsed();
            assert_eq!(page.len(), expected);
        }
        report(term, times);
    }

    let mut times = [Duration::ZERO; 20];
    for (i, elapsed) in times.iter_mut().enumerate() {
        let start = Instant::now();
        db.checkpoint(SIZE - 1 - i, i as u64).await.unwrap();
        *elapsed = start.elapsed();
    }
    report("Queue checkpoint", times);
    let (queue, ms) = db.playback(false).await.unwrap();
    assert_eq!((queue.tracks.len(), queue.index, ms), (SIZE, SIZE - 20, 19));
    assert_eq!(queue.current(), Some(&generate(SIZE - 20)));

    for (batch, elapsed) in times.iter_mut().enumerate() {
        let len = SIZE + batch * 5;
        let tail = (len..len + 5).map(generate).collect();
        let anchor = (len - 1, generate(len - 1).id);
        let start = Instant::now();
        db.append_playback(PlaybackAppend {
            offset: len,
            last: anchor,
            shuffle: false,
            tracks: tail,
            index: len - 1,
            position_ms: 0,
            context: None,
        })
        .await
        .unwrap();
        *elapsed = start.elapsed();
    }
    report("Append 5 new tracks to queue", times);
    let (queue, ms) = db.playback(false).await.unwrap();
    assert_eq!(
        (queue.tracks.len(), queue.index, ms),
        (SIZE + 100, SIZE + 94, 0)
    );
    let mut full = queue;
    for id in SIZE + 100..SIZE + 105 {
        full.push(generate(id));
    }
    let start = Instant::now();
    db.save_playback(full, 0).await.unwrap();
    eprintln!("Full queue rewrite with 5 new tracks {:?}", start.elapsed());
}

#[tokio::test]
async fn profile_large_catalog_context() {
    let (_temp, storage) = storage();
    let db = Database::open(&storage).unwrap();
    let mut queue = Queue::default();
    let list = Queue::restore((0..SIZE).map(generate).collect(), 0);
    queue.play_from(list, None, false);
    let start = Instant::now();
    db.save_playback(queue, 0).await.unwrap();
    eprintln!(
        "Initial playback context ({SIZE} rows) {:?}",
        start.elapsed()
    );

    let mut times = [Duration::ZERO; 20];
    for (i, elapsed) in times.iter_mut().enumerate() {
        let append = PlaybackAppend {
            offset: i + 1,
            last: (i, generate(i).id),
            shuffle: false,
            tracks: vec![generate(i + 1)],
            index: i + 1,
            position_ms: 0,
            context: Some(ContextCursor {
                slot: i + 1,
                index: i + 1,
                boundary: None,
                search_end: None,
            }),
        };
        let start = Instant::now();
        db.append_playback(append).await.unwrap();
        *elapsed = start.elapsed();
    }
    report("Context append with new track", times);
    let (queue, _) = db.playback(false).await.unwrap();
    assert_eq!(queue.tracks, (0..=20).map(generate).collect::<Vec<_>>());
    assert_eq!(queue.index, 20);
    let context = queue.context.unwrap();
    assert_eq!(context.slot, Some(20));
    let list = context.list;
    assert_eq!((list.tracks.len(), list.index), (SIZE, 20));
    assert!(db.get(generate(21).id).await.unwrap().is_none());
}
