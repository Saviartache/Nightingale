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
    assert_eq!(rows(&model), ["1", "3", "1"]);
    assert_eq!(model.player.queue.upcoming(true), Some(&track(7)));
    let _ = model.player_action(Player::Key(MediaKey::Previous));
    assert_eq!(model.player.queue.current(), Some(&track(3)));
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
    assert_eq!(model.player.queue.upcoming(true), Some(&track(3)));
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
