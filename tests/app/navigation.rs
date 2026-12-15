use super::*;
use crate::core::queue::Repeat;

fn press(model: &mut Model, key: MediaKey) {
    let _ = model.update(Message::Player(Player::Key(key)));
}

#[tokio::test]
async fn previous_at_five_seconds_rewinds_then_a_second_press_changes_tracks() {
    let (_temp, mut model, calls) = playing();
    assert!(model.player.queue.select(2));
    model.player.position = 5_000;
    model.player.streaming = true;
    let revision = model.native.revision();

    press(&mut model, MediaKey::Previous);
    assert_eq!(model.player.queue.index, 2);
    assert_eq!(model.player.position, 0);
    assert!(model.player.playing && model.player.streaming && model.player.recorded);
    assert_ne!(model.native.revision(), revision);
    let _ = model.audio(revision, PlaybackEvent::Position(5_250));
    let _ = model.audio(revision, PlaybackEvent::Ended);
    assert_eq!(model.player.position, 0);
    assert_eq!(calls.load(Ordering::SeqCst), 0);

    press(&mut model, MediaKey::Previous);
    assert_eq!(model.player.queue.index, 1);
    assert!(model.player.starting());
    assert!(!model.player.recorded);
}

#[tokio::test]
async fn previous_before_five_seconds_follows_shuffle_and_skips_unavailable_tracks() {
    let (_temp, mut model, _) = playing();
    assert!(model.player.queue.restore_order(vec![3, 1, 0, 2]));
    model.player.queue.tracks[1].provider = "offline".into();
    model.player.queue.repeat = Repeat::One;
    model.player.position = 4_999;

    press(&mut model, MediaKey::Previous);
    assert_eq!(model.player.queue.index, 3);
    assert_eq!(model.player.position, 0);
    assert!(model.player.starting());
    press(&mut model, MediaKey::Next);
    assert_eq!(model.player.queue.index, 0);
    assert_eq!(
        model.player.queue.shuffle_order(),
        Some([3, 1, 0, 2].as_slice())
    );
}

#[tokio::test]
async fn previous_rewinds_a_single_paused_stream_even_without_a_known_duration() {
    let (_temp, mut model, _) = playing();
    model.player.queue.tracks.truncate(1);
    model.player.duration = 0;
    press(&mut model, MediaKey::Pause);
    for (repeat, position) in [(Repeat::Off, 9_000), (Repeat::All, 1_000)] {
        model.player.queue.repeat = repeat;
        model.player.position = position;
        let revision = model.native.revision();
        press(&mut model, MediaKey::Previous);
        assert_eq!(model.player.position, 0);
        assert_ne!(model.native.revision(), revision);
        assert!(model.player.active && model.player.recorded);
        assert!(!model.player.playing && !model.player.starting());

        let revision = model.native.revision();
        press(&mut model, MediaKey::Previous);
        press(&mut model, MediaKey::Next);
        assert_eq!(model.native.revision(), revision);
        assert!(!model.player.starting());
    }
}

#[tokio::test]
async fn next_only_wraps_with_repeat_all_and_keeps_distinct_queue_slots() {
    let (_temp, mut model, _) = playing();
    model.player.queue = Queue::restore(vec![track(1), track(1)], 1);
    model.player.position = 25_000;
    press(&mut model, MediaKey::Next);
    assert_eq!(model.player.position, 25_000);
    assert!(model.player.playing);
    model.player.queue.repeat = Repeat::All;
    press(&mut model, MediaKey::Next);
    assert_eq!(model.player.queue.index, 0);
    assert_eq!(model.player.position, 0);
    assert!(model.player.starting());
    press(&mut model, MediaKey::Previous);
    assert_eq!(model.player.queue.index, 1);
}

#[tokio::test]
async fn navigating_while_paused_selects_silently_until_play() {
    let (_temp, mut model, _) = playing();
    model.player.queue.tracks[1].duration_ms = 9_000;
    press(&mut model, MediaKey::Pause);
    press(&mut model, MediaKey::Next);
    assert_eq!(model.player.queue.index, 1);
    assert_eq!(model.player.duration, 9_000);
    assert!(!model.player.starting() && !model.player.playing);
    press(&mut model, MediaKey::Previous);
    assert_eq!(model.player.queue.index, 0);
    assert!(!model.player.starting() && !model.player.playing);
    press(&mut model, MediaKey::Play);
    assert!(model.player.starting());
}

#[tokio::test]
async fn previous_resets_a_restored_position_without_restarting_pending_lookups() {
    let (_temp, mut model, _) = playing();
    model.player = Playback::restore(Queue::restore(vec![track(0)], 0), 2_500);
    press(&mut model, MediaKey::Previous);
    assert_eq!(model.player.position, 0);
    assert!(!model.player.starting() && !model.player.active);
    model.player.position = 10_000;
    press(&mut model, MediaKey::Play);
    let ticket = model.player.revision;
    press(&mut model, MediaKey::Previous);
    assert_eq!(model.player.position, 0);
    assert_eq!(model.player.revision, ticket);
    assert!(model.player.starting());
}

#[tokio::test]
async fn skip_buttons_reflect_playable_neighbors_and_allow_rewind_without_a_previous_track() {
    let (_temp, mut model, _) = playing();
    assert!(!model.can_skip(false));
    assert!(model.can_skip(true));
    model.player.queue.repeat = Repeat::All;
    for track in &mut model.player.queue.tracks[1..] {
        track.provider = "offline".into();
    }
    assert!(!model.can_skip(false));
    assert!(!model.can_skip(true));
    model.player.position = 2_500;
    assert!(model.can_skip(false));
    press(&mut model, MediaKey::Next);
    assert_eq!(model.player.position, 2_500);
    press(&mut model, MediaKey::Previous);
    assert_eq!(model.player.position, 0);
    assert!(model.player.playing && model.player.recorded);
    model.player.queue.tracks[2].local_path = Some("music/two.flac".into());
    assert!(model.can_skip(false) && model.can_skip(true));

    let _ = model.player_action(Player::Clear);
    let revision = model.native.revision();
    assert!(!model.can_skip(false) && !model.can_skip(true));
    press(&mut model, MediaKey::Previous);
    press(&mut model, MediaKey::Next);
    assert_eq!(model.native.revision(), revision);
    assert!(!model.player.active && !model.player.starting());
}
