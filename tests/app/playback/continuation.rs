use super::*;
use crate::app::preferences::Action;
use crate::core::queue::Repeat;

fn last() -> (tempfile::TempDir, Model) {
    let (temp, mut model, _) = playing();
    model.config.smart_queue = true;
    model.config.search_artists = false;
    model.config.preload_next = false;
    model.player.queue.select(3);
    model.player.position = 55_000;
    (temp, model)
}

#[tokio::test]
async fn only_the_last_available_song_starts_one_lookup_near_its_end() {
    let (_temp, mut model) = last();
    model.player.queue.select(2);
    assert_eq!(model.prefetch().units(), 0);
    model.player.queue.tracks[3].provider = "offline".into();
    model.player.position = 0;
    assert_eq!(model.prefetch().units(), 0);
    let rev = model.native.revision();
    let _task = model.audio(rev, PlaybackEvent::Position(55_000));
    assert!(model.player.searching());
    assert_eq!(model.prefetch().units(), 0);
    let ticket = model.player.continuation.ticket;
    let _ = model.update(Message::Suggested(ticket, Ok(vec![track(4), track(5)])));
    assert_eq!(model.player.queue.index, 2);
    assert_eq!(model.player.queue.tracks.len(), 6);
    let _ = model.audio(rev, PlaybackEvent::Ended);
    assert_eq!(model.player.queue.index, 4);
    assert!(model.player.starting());
}

#[tokio::test]
async fn suggestions_do_not_requeue_played_tracks_or_repeat_the_same_match() {
    let (_temp, mut model) = last();
    let _ = model.prefetch();
    let ticket = model.player.continuation.ticket;
    let _ = model.suggested(ticket, Ok(vec![track(1), track(4), track(5), track(4)]));
    assert_eq!(
        model.player.queue.tracks,
        (0..6).map(track).collect::<Vec<_>>()
    );
    assert_eq!(model.player.queue.upcoming(true), Some(&track(4)));
    assert_eq!(model.player.continuation.added, 2);
}

#[tokio::test]
async fn short_shuffled_queue_waits_for_one_late_batch_and_starts_it_once() {
    let (_temp, mut model) = last();
    assert!(model.player.queue.restore_order(vec![1, 0, 2, 3]));
    let _end = model.audio(model.native.revision(), PlaybackEvent::Ended);
    assert!(model.player.starting() && !model.player.active);
    let ticket = model.player.continuation.ticket;
    for _ in 0..2 {
        let _ = model.suggested(ticket, Ok(vec![track(4)]));
    }
    let queue = &model.player.queue;
    assert_eq!(queue.shuffle_order(), Some([1, 0, 2, 3, 4].as_slice()));
    assert_eq!(queue.current(), Some(&track(4)));
    assert!(model.player.starting() && !model.player.searching());
}

#[tokio::test]
async fn manual_changes_and_settings_cancel_a_search_even_after_end() {
    for action in [
        Message::Player(Player::Clear),
        Message::Player(Player::Key(MediaKey::Pause)),
        Message::Player(Player::Repeat),
        Message::Preference(Action::SmartQueue(false)),
        Message::Preference(Action::AutoAdvance(false)),
        Message::Player(Player::Append(0)),
    ] {
        let (_temp, mut model) = last();
        model.catalog.tracks.push(track(8));
        let _end = model.audio(model.native.revision(), PlaybackEvent::Ended);
        let ticket = model.player.continuation.ticket;
        let _manual = model.update(action);
        let _ = model.suggested(ticket, Ok(vec![track(4)]));
        assert!(!model.player.searching());
        assert!(!model.player.queue.tracks.contains(&track(4)));
    }
}

#[tokio::test]
async fn automatic_additions_stop_at_the_limit_until_the_queue_is_replaced() {
    let (_temp, mut model) = last();
    model.player.continuation.added = 199;
    let _request = model.prefetch();
    let ticket = model.player.continuation.ticket;
    let _ = model.suggested(ticket, Ok(vec![track(4), track(5)]));
    assert_eq!(model.player.queue.tracks.len(), 5);
    assert_eq!(model.player.continuation.added, 200);
    model.player.queue.select(4);
    assert_eq!(model.prefetch().units(), 0);
    let _ = model.update(Message::Player(Player::Clear));
    assert_eq!(model.player.continuation.added, 0);
}

#[tokio::test]
async fn repeat_disabled_autoplay_and_empty_results_never_loop() {
    let (_temp, mut model) = last();
    for repeat in [Repeat::One, Repeat::All] {
        model.player.queue.repeat = repeat;
        assert_eq!(model.prefetch().units(), 0);
    }
    model.player.queue.repeat = Repeat::Off;
    model.config.auto_advance = false;
    assert_eq!(model.prefetch().units(), 0);
    model.config.auto_advance = true;
    let _request = model.prefetch();
    let ticket = model.player.continuation.ticket;
    let _ = model.suggested(ticket, Ok(Vec::new()));
    assert_eq!(model.prefetch().units(), 0);
    let _ = model.audio(model.native.revision(), PlaybackEvent::Ended);
    assert!(!model.player.active && !model.player.starting());
    assert_eq!(model.player.queue.tracks.len(), 4);
}
