use super::{Database, Queue, storage, track};
use crate::core::queue::Context;
use crate::database::SavedPlayback;

#[path = "queue/append.rs"]
mod append;
#[path = "queue/context.rs"]
mod context;

fn saved_queue(ids: &[u8], index: usize) -> Queue {
    let tracks = ids
        .iter()
        .map(|id| {
            let mut item = track();
            item.id = format!("local:{id}");
            item.source_id = id.to_string();
            item
        })
        .collect();
    Queue::restore(tracks, index)
}

#[tokio::test]
async fn only_the_first_start_resumes_and_a_checkpoint_clears_the_request() {
    let (_temp, storage) = storage();
    let db = Database::open(&storage).unwrap();
    let session = || SavedPlayback {
        queue: saved_queue(&[1, 2, 3], 1),
        position_ms: 4200,
        resume: true,
    };
    db.save_session(session()).await.unwrap();
    let reopened = Database::open(&storage).unwrap();
    assert!(reopened.take_session(false).await.unwrap().resume);
    let next = db.take_session(false).await.unwrap();
    assert!(!next.resume);
    assert_eq!((next.queue.index, next.position_ms), (1, 4200));

    db.save_session(session()).await.unwrap();
    db.checkpoint(2, 0).await.unwrap();
    let next = db.take_session(false).await.unwrap();
    assert!(!next.resume);
    assert_eq!((next.queue.index, next.position_ms), (2, 0));
}

#[tokio::test]
async fn startup_compacts_old_duplicates_in_play_order_and_keeps_the_active_slot() {
    let (_temp, storage) = storage();
    let db = Database::open(&storage).unwrap();
    let mut queue = saved_queue(&[1, 2, 3, 1, 2, 4], 3);
    // Playback order is 2, 4, active 1, 1, 2, 3.
    assert!(queue.restore_order(vec![4, 5, 3, 0, 1, 2]));
    let mut list = saved_queue(&[1, 2, 1], 0);
    assert!(list.restore_order(vec![0, 2, 1]));
    queue.context = Some(Box::new(Context {
        list,
        provider: None,
        slot: Some(0),
        boundary: Some(0),
        search_end: None,
    }));
    db.save_session(SavedPlayback {
        queue,
        position_ms: 4200,
        resume: true,
    })
    .await
    .unwrap();

    let session = db.take_session(false).await.unwrap();
    assert!(session.resume);
    assert_eq!(session.position_ms, 4200);
    assert_eq!(session.queue.current(), Some(&track()));
    assert_eq!((session.queue.index, session.queue.rank()), (2, 1));
    assert_eq!(session.queue.shuffle_order(), Some([3, 2, 0, 1].as_slice()));

    let (saved, position) = db.playback(false).await.unwrap();
    assert_eq!(position, 4200);
    assert_eq!(saved.index, session.queue.index);
    assert_eq!(saved.tracks, saved_queue(&[2, 3, 1, 4], 2).tracks);
    assert_eq!(saved.shuffle_order(), session.queue.shuffle_order());
    let context = saved.context.unwrap();
    assert_eq!(context.slot, Some(2));
    assert_eq!(context.list.tracks, saved_queue(&[1, 2, 1], 0).tracks);
    assert!(!db.take_session(false).await.unwrap().resume);
    db.checkpoint(0, 123).await.unwrap();
    let (saved, position) = db.playback(false).await.unwrap();
    assert_eq!(saved.current().unwrap().id, "local:2");
    assert_eq!(position, 123);
}

#[tokio::test]
async fn playback_registers_new_tracks_and_preserves_edits_in_recent_history() {
    let (_temp, storage) = storage();
    let db = Database::open(&storage).unwrap();
    let mut second = track();
    second.id = "local:2".into();
    second.source_id = "2".into();
    db.record_playback(track()).await.unwrap();
    db.record_playback(second.clone()).await.unwrap();
    let mut edited = track();
    edited.title = "My title".into();
    db.edit(edited.clone()).await.unwrap();
    db.record_playback(track()).await.unwrap();
    assert_eq!(db.recent().await.unwrap(), [edited, second]);
}

#[tokio::test]
async fn clearing_history_preserves_favorites_playlists_and_playback() {
    let (_temp, storage) = storage();
    let db = Database::open(&storage).unwrap();
    let mut favorite = track();
    favorite.favorite = true;
    let mut second = track();
    second.id = "local:2".into();
    second.source_id = "2".into();
    let tracks = vec![favorite.clone(), second.clone(), favorite.clone()];
    db.save_playback(Queue::restore(tracks.clone(), 1), 123)
        .await
        .unwrap();
    let id = db.create_playlist("Keep".into()).await.unwrap();
    db.add_to_playlist(id, second.id.clone()).await.unwrap();
    for played in &tracks {
        db.record_playback(played.clone()).await.unwrap();
    }
    assert_eq!(db.recent().await.unwrap().len(), 2);

    db.clear_history().await.unwrap();
    let reopened = Database::open(&storage).unwrap();
    assert!(reopened.recent().await.unwrap().is_empty());
    reopened.clear_history().await.unwrap();
    assert_eq!(reopened.favorites().await.unwrap(), [favorite]);
    assert_eq!(reopened.playlist(id).await.unwrap(), [second.clone()]);
    let (queue, ms) = reopened.playback(false).await.unwrap();
    assert_eq!((queue.tracks, queue.index, ms), (tracks, 1, 123));
    reopened.record_playback(second.clone()).await.unwrap();
    assert_eq!(reopened.recent().await.unwrap(), [second]);
}

#[tokio::test]
async fn saved_shuffle_keeps_duplicate_slots_and_history_after_checkpoint_and_backup() {
    let (_temp, storage) = storage();
    let db = Database::open(&storage).unwrap();
    let mut list = Queue::restore(vec![track(); 4], 2);
    assert!(list.restore_order(vec![1, 2, 0, 3]));
    db.save_playback(list, 123).await.unwrap();
    db.checkpoint(0, 234).await.unwrap();
    db.backup().await.unwrap();
    db.save_playback(Queue::default(), 0).await.unwrap();
    db.restore().await.unwrap();
    let (mut restored, position) = Database::open(&storage)
        .unwrap()
        .playback(false)
        .await
        .unwrap();
    assert_eq!(position, 234);
    assert!(restored.shuffle);
    assert_eq!(restored.index, 0);
    assert!(restored.previous());
    assert_eq!(restored.index, 2);
    assert!(restored.advance(true));
    assert!(restored.advance(true));
    assert_eq!(restored.index, 3);
    assert!(!restored.advance(true));
    restored.toggle_shuffle();
    db.save_playback(restored, 345).await.unwrap();
    assert!(!db.playback(true).await.unwrap().0.shuffle);
}

#[tokio::test]
async fn upgrading_a_legacy_context_keeps_its_manual_queue_and_cursor() {
    let (_temp, storage) = storage();
    let db = Database::open(&storage).unwrap();
    let mut queue = saved_queue(&[1, 2], 0);
    queue.play_from(saved_queue(&[3, 4], 0), None, false);
    db.save_playback(queue, 123).await.unwrap();
    db.run(|db, _| {
        db.execute_batch(
            "ALTER TABLE playback_context DROP COLUMN search_end;
             PRAGMA user_version=6;",
        )?;
        Ok(())
    })
    .await
    .unwrap();
    let db = Database::open(&storage).unwrap();
    let (queue, ms) = db.playback(false).await.unwrap();
    assert_eq!(ms, 123);
    assert_eq!(queue.current().unwrap().id, "local:3");
    assert_eq!(queue.upcoming(true).unwrap().id, "local:2");
    assert_eq!(queue.context.unwrap().search_end, None);
}

#[tokio::test]
async fn legacy_backup_migrates_in_isolation_and_keeps_saved_position() {
    let (_temp, storage) = storage();
    let db = Database::open(&storage).unwrap();
    db.save_playback(saved_queue(&[1, 2], 1), 1234)
        .await
        .unwrap();
    db.backup().await.unwrap();
    let path = storage.resolve("backups/database.sqlite3").unwrap();
    {
        let old = rusqlite::Connection::open(&path).unwrap();
        old.execute_batch(
            "ALTER TABLE playback_queue DROP COLUMN resume;
             DROP TABLE playback_context;
             DROP TABLE playback_context_tracks;
             DROP TABLE smart_playlists;
             DROP TABLE artwork_previews;
             ALTER TABLE playback_queue DROP COLUMN shuffle_rank;
             PRAGMA user_version=1;",
        )
        .unwrap();
    }
    db.save_playback(Queue::default(), 0).await.unwrap();
    db.restore().await.unwrap();
    let session = db.take_session(true).await.unwrap();
    assert!(!session.resume);
    let (queue, ms) = (session.queue, session.position_ms);
    assert!(queue.shuffle);
    assert_eq!((queue.index, ms), (1, 1234));
    let old = rusqlite::Connection::open(path).unwrap();
    let version: u32 = old
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .unwrap();
    assert_eq!(version, 1);
}

#[tokio::test]
async fn invalid_queue_cannot_replace_the_live_library() {
    let (_temp, storage) = storage();
    let db = Database::open(&storage).unwrap();
    let path = storage.resolve("backups/database.sqlite3").unwrap();
    for corrupt in [
        "UPDATE playback_queue SET shuffle_rank=1",
        "UPDATE playback_queue SET shuffle_rank=0 WHERE slot=0",
        "UPDATE playback_queue SET shuffle_rank=NULL WHERE slot=1",
        "UPDATE playback_queue SET position_ms=0",
        "UPDATE track_sources SET preferred=0",
    ] {
        let mut list = Queue::restore(vec![track(); 3], 1);
        assert!(list.restore_order(vec![1, 0, 2]));
        db.save_playback(list, 123).await.unwrap();
        db.backup().await.unwrap();
        rusqlite::Connection::open(&path)
            .unwrap()
            .execute_batch(corrupt)
            .unwrap();
        db.save_playback(Queue::restore(vec![track()], 0), 456)
            .await
            .unwrap();
        assert!(db.restore().await.is_err(), "{corrupt}");
        let (queue, ms) = db.playback(false).await.unwrap();
        assert_eq!((queue.tracks, queue.index, ms), (vec![track()], 0, 456));
    }
}

#[tokio::test]
async fn invalid_playback_position_preserves_the_saved_queue() {
    let (_temp, storage) = storage();
    let db = Database::open(&storage).unwrap();
    let mut list = Queue::restore(vec![track(); 2], 1);
    assert!(list.restore_order(vec![1, 0]));
    db.save_playback(list, 42).await.unwrap();
    let mut invalid = Queue::restore(vec![track()], 0);
    invalid.index = 1;
    assert!(db.save_playback(invalid, 0).await.is_err());
    assert!(db.save_playback(Queue::default(), u64::MAX).await.is_err());
    let (queue, ms) = db.playback(false).await.unwrap();
    assert_eq!(queue.shuffle_order(), Some([1, 0].as_slice()));
    assert_eq!((queue.tracks, queue.index, ms), (vec![track(); 2], 1, 42));
}

#[tokio::test]
async fn snapshot_accepts_gaps_when_a_cascade_removed_the_current_track() {
    let (_temp, storage) = storage();
    let db = Database::open(&storage).unwrap();
    let mut list = Queue::restore(vec![track(); 3], 1);
    assert!(list.restore_order(vec![2, 1, 0]));
    db.save_playback(list, 123).await.unwrap();
    db.backup().await.unwrap();
    rusqlite::Connection::open(storage.resolve("backups/database.sqlite3").unwrap())
        .unwrap()
        .execute_batch("DELETE FROM playback_queue WHERE slot=1")
        .unwrap();
    db.restore().await.unwrap();
    let (queue, ms) = db.playback(false).await.unwrap();
    assert_eq!(ms, 0);
    assert_eq!(queue.shuffle_order(), Some([1, 0].as_slice()));
    db.checkpoint(1, 1200).await.unwrap();
    let (queue, ms) = db.playback(false).await.unwrap();
    assert_eq!((queue.index, ms), (1, 1200));
}
