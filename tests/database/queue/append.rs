use super::{Database, Queue, storage, track};
use crate::core::Track;
use crate::database::PlaybackAppend;

fn song(id: usize) -> Track {
    Track {
        id: format!("local:{id}"),
        source_id: id.to_string(),
        ..track()
    }
}

#[tokio::test]
async fn appending_preserves_existing_slots_and_advances_into_the_new_tail() {
    let (_temp, storage) = storage();
    let db = Database::open(&storage).unwrap();
    for shuffled in [false, true] {
        let mut queue = Queue::restore(vec![song(1), song(2), song(1)], 2);
        if shuffled {
            assert!(queue.restore_order(vec![1, 2, 0]));
        }
        db.save_playback(queue, 123).await.unwrap();
        let last = if shuffled { 0 } else { 2 };
        let anchor = (last, song(1).id);
        db.append_playback(PlaybackAppend {
            offset: 3,
            last: anchor,
            shuffle: shuffled,
            tracks: vec![song(3), song(4)],
            index: last,
            position_ms: 321,
            context: None,
        })
        .await
        .unwrap();
        let (first, pos) = db.playback(!shuffled).await.unwrap();
        assert_eq!((first.index, pos, first.shuffle), (last, 321, shuffled));
        assert_eq!(first.upcoming(true), Some(&song(3)));
        db.append_playback(PlaybackAppend {
            offset: 5,
            last: (4, song(4).id),
            shuffle: shuffled,
            tracks: vec![song(5)],
            index: 5,
            position_ms: 0,
            context: None,
        })
        .await
        .unwrap();
        let (queue, pos) = db.playback(!shuffled).await.unwrap();
        assert_eq!((queue.index, pos, queue.shuffle), (5, 0, shuffled));
        assert_eq!(
            queue.tracks,
            [song(1), song(2), song(1), song(3), song(4), song(5)]
        );
        if shuffled {
            assert_eq!(queue.shuffle_order(), Some([1, 2, 0, 3, 4, 5].as_slice()));
        }
        db.backup().await.unwrap();
    }
}

#[tokio::test]
async fn invalid_appends_leave_the_catalog_queue_and_position_untouched() {
    let (_temp, storage) = storage();
    let db = Database::open(&storage).unwrap();
    let queue = Queue::restore(vec![song(1), song(2)], 1);
    db.save_playback(queue, 123).await.unwrap();
    for (len, id, shuffle, index, tail) in [
        (3, 2, false, 1, vec![song(3)]),
        (2, 1, false, 1, vec![song(3)]),
        (2, 2, true, 1, vec![song(3)]),
        (2, 2, false, 3, vec![song(3)]),
        (2, 2, false, 1, vec![song(3), Track::default()]),
    ] {
        let result = db
            .append_playback(PlaybackAppend {
                offset: len,
                last: (1, song(id).id),
                shuffle,
                tracks: tail,
                index,
                position_ms: 456,
                context: None,
            })
            .await;
        assert!(result.is_err());
    }
    assert!(db.get(song(3).id).await.unwrap().is_none());
    let (queue, pos) = db.playback(false).await.unwrap();
    assert_eq!((queue.index, pos), (1, 123));
    assert_eq!(queue.tracks, [song(1), song(2)]);
}

#[tokio::test]
async fn append_rejects_gaps_in_slots_and_shuffle_ranks_from_cascades() {
    let (_temp, storage) = storage();
    let db = Database::open(&storage).unwrap();
    for deleted in [1, 2] {
        let mut queue = Queue::restore(vec![song(1), song(2), song(3)], 0);
        assert!(queue.restore_order(vec![2, 1, 0]));
        db.save_playback(queue, 123).await.unwrap();
        db.run(move |db, _| {
            db.execute("DELETE FROM playback_queue WHERE slot=?1", [deleted])?;
            Ok(())
        })
        .await
        .unwrap();
        let result = db
            .append_playback(PlaybackAppend {
                offset: 2,
                last: (0, song(1).id),
                shuffle: true,
                tracks: vec![song(4)],
                index: 0,
                position_ms: 456,
                context: None,
            })
            .await;
        assert!(result.is_err());
        let (queue, pos) = db.playback(false).await.unwrap();
        assert_eq!((queue.tracks.len(), queue.index, pos), (2, 0, 123));
        assert_eq!(queue.shuffle_order(), Some([1, 0].as_slice()));
    }
}
