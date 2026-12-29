use super::*;
use futures::StreamExt;
use iced_runtime::{Action::Output, task::into_stream};
use std::sync::Arc;

fn song(id: usize) -> Track {
    Track {
        id: format!("service:{id}"),
        provider: "service".into(),
        source_id: id.to_string(),
        title: format!("Track {id}"),
        ..Track::default()
    }
}

fn ready() -> (tempfile::TempDir, Model) {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let (mut model, _) = Arc::new(Bootstrap::isolated(storage).unwrap())
        .start()
        .unwrap();
    model.player.queue = Queue::restore((0..5).map(song).collect(), 0);
    (temp, model)
}

#[tokio::test]
async fn append_coalesces_with_pending_positions_and_yields_to_manual_reorders() {
    let (_temp, mut model) = ready();
    let first = model.save(false);
    assert_eq!(first.units(), 1);
    model.player.queue.push(song(5));
    assert_eq!(model.save_appended(1).units(), 0);
    model.player.position = 800;
    assert_eq!(model.save(false).units(), 0);
    model.player.queue.push(song(6));
    assert_eq!(model.save_appended(1).units(), 0);
    let next = model.saved(Ok(()));
    assert_eq!(next.units(), 1);
    assert!(matches!(model.saving.running, Some(Write::Append(2))));

    model.player.queue.toggle_shuffle();
    assert_eq!(model.save(true).units(), 0);
    model.player.queue.push(song(7));
    assert_eq!(model.save_appended(1).units(), 0);
    let rewrite = model.saved(Ok(()));
    assert_eq!(rewrite.units(), 1);
    assert!(matches!(model.saving.running, Some(Write::Full)));
    assert_eq!(model.saved(Ok(())).units(), 0);
}

#[tokio::test]
async fn empty_prefix_or_reordered_tail_uses_a_snapshot() {
    let (_temp, mut model) = ready();
    assert_eq!(model.save_appended(5).units(), 1);
    assert!(matches!(model.saving.running, Some(Write::Full)));
    assert_eq!(model.saved(Ok(())).units(), 0);
    assert!(model.player.queue.restore_order(vec![1, 0, 4, 3, 2]));
    assert_eq!(model.save_appended(2).units(), 1);
    assert!(matches!(model.saving.running, Some(Write::Full)));
}

#[tokio::test]
async fn stale_append_retries_once_as_a_snapshot_and_respects_disabled_persistence() {
    let (_temp, mut model) = ready();
    model.config.restore_queue = false;
    assert_eq!(model.save_appended(1).units(), 0);
    model.config.restore_queue = true;
    assert_eq!(model.save_appended(0).units(), 0);
    assert_eq!(model.save_appended(2).units(), 1);
    let retry = model.saved(Err("stale".into()));
    assert_eq!(retry.units(), 1);
    assert!(matches!(model.saving.running, Some(Write::Full)));
    assert!(model.notice.is_none());
    assert_eq!(model.saved(Err("full".into())).units(), 0);
    assert_eq!(model.notice, Some((true, "full".into())));
    assert_eq!(model.save_appended(1).units(), 1);
    assert!(matches!(model.saving.running, Some(Write::Full)));
}

async fn run_save(model: &mut Model, write: Write) {
    let mut actions = into_stream(model.persist(write)).unwrap();
    let Some(Output(Message::Saved(result))) = actions.next().await else {
        panic!("missing save result")
    };
    result.unwrap();
    assert_eq!(model.saved(Ok(())).units(), 0);
}

#[tokio::test]
async fn replaying_a_catalog_track_rewrites_slots_even_when_the_length_stays_the_same() {
    let (_temp, mut model) = ready();
    model.player.queue = Queue::default();
    let list = Queue::restore(vec![song(1), song(2), song(1), song(3)], 0);
    model.player.queue.play_from(list, None, false);
    assert!(model.player.queue.advance(true));
    run_save(&mut model, Write::Full).await;

    let before = model.player.queue.tracks.len();
    assert!(model.player.queue.advance(true));
    assert_eq!(model.player.queue.tracks, [song(2), song(1)]);
    let write = Write::step(&model.player.queue, before);
    run_save(&mut model, write).await;
    model.player.position = 1234;
    run_save(&mut model, Write::Position).await;
    let (queue, ms) = model.db.playback(false).await.unwrap();
    assert_eq!(queue.tracks, [song(2), song(1)]);
    assert_eq!(queue.current(), Some(&song(1)));
    assert_eq!(queue.upcoming(true), Some(&song(3)));
    assert_eq!(ms, 1234);
}

#[tokio::test]
async fn search_appends_preserve_the_boundary_even_after_going_back() {
    let (_temp, mut model) = ready();
    let list = std::mem::take(&mut model.player.queue);
    model.player.queue.play_search(list, None, false);
    run_save(&mut model, Write::Full).await;
    assert!(model.player.queue.advance(true));
    assert!(model.player.queue.previous());
    model.player.queue.push(song(9));
    run_save(&mut model, Write::Append(2)).await;
    let (mut queue, _) = model.db.playback(false).await.unwrap();
    assert_eq!(queue.current(), Some(&song(0)));
    assert_eq!(queue.context.as_ref().unwrap().search_end, Some(1));
    assert!(queue.advance(false));
    assert_eq!(queue.current(), Some(&song(1)));
    assert_eq!(queue.upcoming(true), Some(&song(2)));
}

#[tokio::test]
async fn leaving_a_search_for_the_queue_drops_the_saved_context_without_a_slot() {
    let (_temp, mut model) = ready();
    model.player.queue = Queue::default();
    let list = Queue::restore(vec![song(1)], 0);
    model.player.queue.play_search(list, None, false);
    model.player.queue.push(song(8));
    model.player.queue.insert_next(song(7));
    assert!(model.player.queue.advance(true));
    model.player.queue.remove(0);
    assert!(model.player.queue.context.as_ref().unwrap().slot.is_none());
    run_save(&mut model, Write::Full).await;
    while model.player.queue.current() != Some(&song(8)) {
        let before = model.player.queue.tracks.len();
        assert!(model.player.queue.advance(true));
        let write = Write::step(&model.player.queue, before);
        run_save(&mut model, write).await;
    }
    let (queue, _) = model.db.playback(false).await.unwrap();
    assert_eq!(queue.current(), Some(&song(8)));
    assert!(queue.context.is_none());
}

#[tokio::test]
async fn completed_tracks_coalesce_as_appends_even_if_the_user_goes_back_during_save() {
    let (_temp, mut model) = ready();
    let list = std::mem::take(&mut model.player.queue);
    model
        .player
        .queue
        .play_from(list, Some("service".into()), false);
    assert_eq!(model.save(true).units(), 1);
    for before in 1..=2 {
        assert!(model.player.queue.advance(true));
        let write = Write::step(&model.player.queue, before);
        assert_eq!(model.persist(write).units(), 0);
    }
    assert!(model.player.queue.previous());
    assert_eq!(model.save(false).units(), 0);
    assert_eq!(model.saved(Ok(())).units(), 1);
    assert!(matches!(model.saving.running, Some(Write::Append(2))));
    assert_eq!(model.saving.context.unwrap().slot, 2);
    assert_eq!(model.player.queue.index, 1);
    assert_eq!(model.saved(Ok(())).units(), 0);
    assert!(model.player.queue.advance(true));
    assert_eq!(model.save(false).units(), 1);
    assert!(matches!(model.saving.running, Some(Write::Position)));
}
