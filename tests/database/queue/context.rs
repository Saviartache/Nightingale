use super::{Database, Queue, storage, track};
use crate::core::{Track, queue::Context};
use crate::database::{ContextCursor, PlaybackAppend};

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
        search_end: None,
    }));
    queue
}

fn resumed_context() -> PlaybackAppend {
    PlaybackAppend {
        offset: 2,
        last: (0, track().id),
        shuffle: true,
        tracks: vec![song(3), song(4)],
        index: 0,
        position_ms: 67,
        context: Some(ContextCursor {
            slot: 2,
            index: 3,
            boundary: Some(1),
            search_end: None,
        }),
    }
}

#[tokio::test]
async fn startup_compacts_the_search_boundary_with_the_played_rows() {
    let (_temp, storage) = storage();
    let db = Database::open(&storage).unwrap();
    let mut queue = Queue::restore(vec![song(4), song(4)], 1);
    queue.play_search(Queue::restore(vec![song(1), song(2)], 0), None, false);
    queue.push(song(8));
    db.save_playback(queue, 123).await.unwrap();
    let saved = db.take_session(false).await.unwrap();
    assert_eq!(saved.queue.tracks, [song(4), song(1), song(8)]);
    let (queue, _) = db.playback(false).await.unwrap();
    assert_eq!(queue.context.as_ref().unwrap().search_end, Some(1));
    assert_eq!(queue.upcoming(true), Some(&song(2)));
}

#[tokio::test]
async fn search_keeps_play_next_but_skips_the_manual_tail_after_restore_and_cascade() {
    let (_temp, storage) = storage();
    let db = Database::open(&storage).unwrap();
    for shuffled in [false, true] {
        let mut queue = Queue::restore(vec![track(), song(8)], 0);
        if shuffled {
            assert!(queue.restore_order(vec![0, 1]));
        }
        queue.play_search(Queue::restore(vec![song(1), song(2)], 0), None, false);
        queue.insert_next(song(7));
        db.save_playback(queue, 123).await.unwrap();
        let (mut saved, _) = db.playback(false).await.unwrap();
        assert_eq!(saved.upcoming(true), Some(&song(7)));
        assert!(saved.advance(true));
        assert_eq!(saved.upcoming(true), Some(&song(2)));
        db.run(|db, _| {
            db.execute("DELETE FROM playback_queue WHERE slot=0", [])?;
            Ok(())
        })
        .await
        .unwrap();
        let (mut queue, ms) = db.playback(false).await.unwrap();
        assert_eq!((queue.rank(), ms), (0, 123));
        assert_eq!(queue.context.as_ref().unwrap().search_end, Some(1));
        assert_eq!(queue.upcoming(true), Some(&song(7)));
        assert!(queue.advance(true));
        assert_eq!(queue.upcoming(true), Some(&song(2)));
        assert!(queue.advance(true));
        assert!(queue.upcoming(true).is_none());
        assert!(queue.tracks.contains(&song(8)));
    }
}

#[tokio::test]
async fn appending_a_catalog_row_preserves_history_and_an_independent_playback_position() {
    let (_temp, storage) = storage();
    let db = Database::open(&storage).unwrap();
    db.save_playback(selection(), 123).await.unwrap();
    db.append_playback(resumed_context()).await.unwrap();
    let (queue, ms) = Database::open(&storage)
        .unwrap()
        .playback(false)
        .await
        .unwrap();
    assert_eq!((queue.index, ms), (0, 67));
    assert_eq!(queue.tracks, [track(), song(2), song(3), song(4)]);
    assert_eq!(queue.shuffle_order(), Some([1, 0, 2, 3].as_slice()));
    assert_eq!(queue.upcoming(true), Some(&song(3)));
    let context = queue.context.unwrap();
    assert_eq!(context.provider.as_deref(), Some("test"));
    assert_eq!((context.slot, context.boundary), (Some(2), Some(1)));
    assert_eq!(context.list.index, 3);
    assert_eq!(context.list.shuffle_order(), Some([1, 3, 0, 2].as_slice()));
    assert!(db.get(song(1).id).await.unwrap().is_none());
}

#[tokio::test]
async fn invalid_context_appends_roll_back_both_queues_and_the_catalog() {
    let (_temp, storage) = storage();
    let db = Database::open(&storage).unwrap();
    db.save_playback(selection(), 123).await.unwrap();
    for (slot, index, boundary) in [(1, 3, 1), (4, 3, 1), (2, 0, 1), (2, 4, 1), (2, 3, 4)] {
        let mut append = resumed_context();
        append.context = Some(ContextCursor {
            slot,
            index,
            boundary: Some(boundary),
            search_end: None,
        });
        assert!(db.append_playback(append).await.is_err());
    }
    for end in [1, 4] {
        let mut append = resumed_context();
        append.context.as_mut().unwrap().search_end = Some(end);
        assert!(db.append_playback(append).await.is_err());
    }
    for (id, provider, source_id) in [
        ("test:wrong", "test", "3"),
        ("test:3", "different", "3"),
        ("test:3", "test", "wrong"),
    ] {
        let mut append = resumed_context();
        append.tracks[0] = Track {
            id: id.into(),
            provider: provider.into(),
            source_id: source_id.into(),
            ..song(3)
        };
        assert!(db.append_playback(append).await.is_err());
    }
    assert!(db.get(song(3).id).await.unwrap().is_none());
    db.upsert(Track {
        source_id: "different".into(),
        ..song(3)
    })
    .await
    .unwrap();
    assert!(db.append_playback(resumed_context()).await.is_err());
    assert!(db.get(song(4).id).await.unwrap().is_none());
    let (queue, ms) = db.playback(false).await.unwrap();
    assert_eq!((queue.index, ms), (1, 123));
    assert_eq!(queue.tracks, [track(), song(2)]);
    let context = queue.context.unwrap();
    assert_eq!((context.slot, context.boundary), (Some(1), Some(0)));
    assert_eq!(context.list.index, 1);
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
    let mut invalid = selection();
    invalid.context.as_mut().unwrap().search_end = Some(2);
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
        "UPDATE playback_context SET search_end=99",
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
