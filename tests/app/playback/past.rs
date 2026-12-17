use super::*;
use crate::core::queue::Repeat;

fn started(model: &mut Model) {
    model.player.active = true;
    model.player.playing = true;
    let _ = model.audio(model.native.revision(), PlaybackEvent::Started(60_000));
}

fn end(model: &mut Model) {
    started(model);
    let _ = model.audio(model.native.revision(), PlaybackEvent::Ended);
}

fn rows(model: &Model) -> Vec<&str> {
    let queue = &model.player.queue;
    (0..queue.tracks.len())
        .map(|rank| queue.tracks[queue.slot(rank).unwrap()].source_id.as_str())
        .collect()
}

#[tokio::test]
async fn played_results_stay_before_current_without_exposing_the_rest() {
    let (_temp, mut model) = context::search();
    model.config.record_history = false;
    model.config.auto_advance = true;
    end(&mut model);
    assert_eq!(rows(&model), ["1", "2"]);
    end(&mut model);
    assert_eq!(rows(&model), ["1", "2", "3"]);
    assert_eq!(model.player.queue.rank(), 2);

    for (key, rank) in [
        (MediaKey::Previous, 1),
        (MediaKey::Previous, 0),
        (MediaKey::Next, 1),
        (MediaKey::Next, 2),
    ] {
        let _ = model.player_action(Player::Key(key));
        assert_eq!(model.player.queue.rank(), rank);
        assert_eq!(rows(&model), ["1", "2", "3"]);
    }
    assert_eq!(model.player.queue.upcoming(true), Some(&track(4)));
}

#[tokio::test]
async fn only_started_tracks_survive_skips_and_new_catalog_selections() {
    let (_temp, mut model) = context::search();
    started(&mut model);
    let _ = model.player_action(Player::Key(MediaKey::Next));
    assert_eq!(rows(&model), ["1", "2"]);
    let _ = model.player_action(Player::Key(MediaKey::Next));
    assert_eq!(rows(&model), ["1", "3"]);
    started(&mut model);
    model.catalog.page = Page::Favorites;
    model.catalog.tracks = vec![track(1), track(7)];
    let _ = model.player_action(Player::Play(0));
    assert_eq!(rows(&model), ["3", "1"]);
    assert_eq!(model.player.queue.rank(), 1);
    assert_eq!(model.player.queue.upcoming(true), Some(&track(7)));
    let _ = model.player_action(Player::Key(MediaKey::Previous));
    assert_eq!(model.player.queue.current(), Some(&track(3)));
}

#[tokio::test]
async fn replay_moves_a_past_track_behind_the_current_one_before_pending_requests() {
    for shuffled in [false, true] {
        let (_temp, mut model) = context::search();
        started(&mut model);
        let _ = model.player_action(Player::Play(3));
        started(&mut model);
        let _ = model.player_action(Player::Key(MediaKey::Shuffle(shuffled)));
        let _ = model.player_action(Player::Append(4));
        model.catalog.tracks[1].title = "Updated".into();
        let _ = model.player_action(Player::Play(1));
        assert_eq!(rows(&model), ["3", "1", "4"]);
        assert_eq!(model.player.queue.current().unwrap().title, "Updated");
        let context = model.player.queue.context.as_ref().unwrap();
        let next = context.list.slot(context.list.rank() + 1).unwrap();
        assert_eq!(
            model.player.queue.upcoming(true),
            Some(&context.list.tracks[next])
        );
        let _ = model.player_action(Player::Key(MediaKey::Previous));
        assert_eq!(model.player.queue.current(), Some(&track(3)));
    }
}

#[tokio::test]
async fn requeueing_the_active_track_keeps_its_position_and_pending_requests() {
    let (_temp, mut model) = context::search();
    started(&mut model);
    model.player.position = 12_345;
    for action in [Player::Append(1), Player::Append(4), Player::Next(1)] {
        let _ = model.player_action(action);
        assert_eq!(model.player.position, 12_345);
        assert!(model.player.playing && !model.player.queued_only);
    }
    assert_eq!(rows(&model), ["1", "4"]);
}

#[tokio::test]
async fn skipping_past_a_replay_keeps_one_copy_of_the_played_track() {
    let (_temp, mut model) = context::search();
    model.catalog.tracks = vec![track(1), track(2), track(1), track(3)];
    let _ = model.player_action(Player::Play(0));
    started(&mut model);
    for _ in 0..3 {
        let _ = model.player_action(Player::Key(MediaKey::Next));
    }
    assert_eq!(rows(&model), ["1", "3"]);
    assert_eq!(model.player.queue.current(), Some(&track(3)));
}

#[tokio::test]
async fn removing_current_skips_identical_catalog_rows() {
    let (_temp, mut model) = context::search();
    model.catalog.tracks = vec![track(1), track(1), track(3)];
    let _ = model.player_action(Player::Play(0));
    started(&mut model);
    let _ = model.player_action(Player::Remove(0));
    assert_eq!(rows(&model), ["3"]);
    assert_eq!(model.player.queue.current(), Some(&track(3)));
}

#[tokio::test]
async fn readding_the_first_pending_request_moves_it_to_the_end_before_playback() {
    let (_temp, mut model) = context::search();
    let _ = model.player_action(Player::Clear);
    for i in [3, 4, 3] {
        let _ = model.player_action(Player::Append(i));
    }
    assert_eq!(rows(&model), ["4", "3"]);
    let _ = model.player_action(Player::Play(0));
    assert_eq!(rows(&model), ["0", "4", "3"]);
}

#[tokio::test]
async fn removing_current_when_the_next_catalog_track_is_in_the_past_removes_only_current() {
    let (_temp, mut model) = context::search();
    started(&mut model);
    let _ = model.player_action(Player::Play(0));
    started(&mut model);
    assert_eq!(rows(&model), ["1", "0"]);
    let _ = model.player_action(Player::Remove(1));
    assert_eq!(rows(&model), ["1"]);
    assert_eq!(model.player.queue.current(), Some(&track(1)));
    assert_eq!(model.player.queue.upcoming(true).unwrap().id, "test:2");
}

#[tokio::test]
async fn manual_entries_and_catalog_playback_form_one_chronological_past() {
    let (_temp, mut model) = context::search();
    model.config.auto_advance = true;
    end(&mut model);
    let _ = model.player_action(Player::Next(0));
    for _ in 0..3 {
        end(&mut model);
    }
    assert_eq!(rows(&model), ["1", "2", "0", "3", "4"]);
    let _ = model.player_action(Player::Remove(1));
    assert_eq!(rows(&model), ["1", "0", "3", "4"]);
    let _ = model.player_action(Player::SelectQueued(1));
    assert_eq!(model.player.queue.current(), Some(&track(0)));
    assert_eq!(rows(&model), ["1", "3", "4", "0"]);
    assert_eq!(model.player.queue.upcoming(true), Some(&track(1)));
    let _ = model.player_action(Player::Key(MediaKey::Previous));
    assert_eq!(model.player.queue.current(), Some(&track(4)));
    let _ = model.player_action(Player::Key(MediaKey::Previous));
    assert_eq!(model.player.queue.current(), Some(&track(3)));
    let _ = model.player_action(Player::Clear);
    assert!(rows(&model).is_empty());
}

#[tokio::test]
async fn repeat_one_and_replaying_a_complete_list_do_not_grow_the_past() {
    let (_temp, mut model) = context::search();
    model.config.auto_advance = true;
    let _ = model.player_action(Player::Play(0));
    model.player.queue.repeat = Repeat::One;
    end(&mut model);
    assert_eq!(rows(&model), ["0"]);
    model.player.queue.repeat = Repeat::All;
    for step in 1..=12 {
        end(&mut model);
        assert_eq!(model.player.queue.current().unwrap().id, track(step % 5).id);
    }
    assert_eq!(rows(&model), ["0", "1", "2", "3", "4"]);
}
