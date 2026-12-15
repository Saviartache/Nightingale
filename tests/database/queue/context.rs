use super::{Database, Queue, storage, track};
use crate::core::{Track, queue::Context};

fn song(id: usize) -> Track {
    Track {
        id: format!("test:{id}"),
        provider: "test".into(),
        source_id: id.to_string(),
        local_path: None,
        ..track()
    }
}

fn selection() -> Queue {
    let mut list = Queue::restore(vec![song(1), song(2), song(1), song(3)], 1);
    assert!(list.restore_order(vec![1, 3, 0, 2]));
    let mut queue = Queue::restore(vec![track(), song(2)], 1);
    assert!(queue.restore_order(vec![1, 0]));
    queue.context = Some(Box::new(Context {
        list,
        provider: Some("test".into()),
        slot: Some(1),
        boundary: Some(0),
    }));
    queue
}

#[tokio::test]
async fn context_survives_manual_steps_and_backup_without_importing_unplayed_results() {
    let (_temp, storage) = storage();
    let db = Database::open(&storage).unwrap();
    db.save_playback(selection(), 123).await.unwrap();
    assert!(db.get(song(1).id).await.unwrap().is_none());
    assert!(db.get(song(3).id).await.unwrap().is_none());
    db.checkpoint_context(1, 67, song(3), 3).await.unwrap();
    assert_eq!(db.get(song(3).id).await.unwrap(), Some(song(3)));
    let (active, ms) = db.playback(false).await.unwrap();
    assert_eq!((active.index, ms), (1, 67));
    assert_eq!(active.current(), Some(&song(3)));
    db.checkpoint(0, 45).await.unwrap();
    db.backup().await.unwrap();
    db.save_playback(Queue::default(), 0).await.unwrap();
    assert!(db.playback(false).await.unwrap().0.context.is_none());
    db.restore().await.unwrap();
    let (queue, ms) = Database::open(&storage)
        .unwrap()
        .playback(false)
        .await
        .unwrap();
    assert_eq!((queue.index, ms), (0, 45));
    assert_eq!(queue.tracks, [track(), song(3)]);
    let context = queue.context.unwrap();
    assert_eq!(context.provider.as_deref(), Some("test"));
    assert_eq!((context.slot, context.boundary), (Some(1), Some(0)));
    assert_eq!(context.list.index, 3);
    assert_eq!(context.list.tracks, [song(1), song(2), song(1), song(3)]);
    assert_eq!(context.list.shuffle_order(), Some([1, 3, 0, 2].as_slice()));
    assert!(db.get(song(1).id).await.unwrap().is_none());
}

#[tokio::test]
async fn invalid_context_writes_leave_both_queues_and_the_catalog_intact() {
    let (_temp, storage) = storage();
    let db = Database::open(&storage).unwrap();
    db.save_playback(selection(), 123).await.unwrap();
    for (slot, index) in [(0, 3), (1, 0), (1, 10)] {
        assert!(
            db.checkpoint_context(slot, 45, song(3), index)
                .await
                .is_err()
        );
    }
    let mut wrong_service = song(3);
    wrong_service.provider = "different".into();
    assert!(
        db.checkpoint_context(1, 45, wrong_service, 3)
            .await
            .is_err()
    );
    let mut invalid = selection();
    invalid.context.as_mut().unwrap().boundary = Some(4);
    assert!(db.save_playback(invalid, 45).await.is_err());
    assert!(db.get(song(3).id).await.unwrap().is_none());
    let (queue, ms) = db.playback(false).await.unwrap();
    assert_eq!((queue.index, ms), (1, 123));
    assert_eq!(queue.tracks, [track(), song(2)]);
    assert_eq!(queue.context.unwrap().list.index, 1);
}

#[tokio::test]
async fn context_tracks_follow_cascaded_slots_and_tolerate_a_deleted_projection() {
    let (_temp, storage) = storage();
    let db = Database::open(&storage).unwrap();
    db.save_playback(selection(), 123).await.unwrap();
    db.remove_local(track().id).await.unwrap();
    let (queue, ms) = db.playback(false).await.unwrap();
    assert_eq!((queue.index, ms), (0, 123));
    assert_eq!(queue.context.unwrap().slot, Some(0));
    db.checkpoint_context(0, 15, song(3), 3).await.unwrap();
    db.run(|db, _| {
        db.execute("DELETE FROM playback_queue WHERE slot=1", [])?;
        Ok(())
    })
    .await
    .unwrap();
    let (queue, ms) = db.playback(false).await.unwrap();
    assert_eq!(ms, 0);
    assert!(queue.current().is_none());
    assert!(queue.context.unwrap().slot.is_none());
}

#[tokio::test]
async fn broken_context_is_ignored_at_startup_and_rejected_during_restore() {
    let (_temp, storage) = storage();
    let db = Database::open(&storage).unwrap();
    let path = storage.resolve("backups/database.sqlite3").unwrap();
    for corrupt in [
        "UPDATE playback_context_tracks SET shuffled_slot=1",
        "UPDATE playback_context_tracks SET bookmark='{}' WHERE slot=0",
        "UPDATE playback_context SET current_slot=0",
        "UPDATE playback_context SET provider='unrelated'",
        "UPDATE playback_context_tracks SET shuffled_slot=NULL",
    ] {
        db.save_playback(selection(), 123).await.unwrap();
        db.backup().await.unwrap();
        rusqlite::Connection::open(&path)
            .unwrap()
            .execute_batch(corrupt)
            .unwrap();
        assert!(db.restore().await.is_err(), "{corrupt}");
        db.run(move |db, _| {
            db.execute_batch(corrupt)?;
            Ok(())
        })
        .await
        .unwrap();
        let (queue, ms) = db.playback(false).await.unwrap();
        assert_eq!((queue.index, ms), (1, 123));
        assert_eq!(queue.tracks, [track(), song(2)]);
        assert!(queue.context.is_none());
    }
}
