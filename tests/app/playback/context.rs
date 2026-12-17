use super::*;
use crate::core::queue::Repeat;

pub(super) fn search() -> (tempfile::TempDir, Model) {
    let (temp, mut model, _) = playing();
    model.player = Playback::default();
    model.catalog.page = Page::Search("song".into());
    model.catalog.tracks = (0..5).map(track).collect();
    model.catalog.tracks[2].title = track(1).title;
    let _ = model.player_action(Player::Play(1));
    (temp, model)
}

#[tokio::test]
async fn search_plays_from_the_selected_row_without_exposing_other_results() {
    let (_temp, mut model) = search();
    assert_eq!(model.player.queue.tracks, [track(1)]);
    assert!(model.can_skip(true));
    assert!(model.can_skip(false));
    let _ = model.player_action(Player::Key(MediaKey::Next));
    assert_eq!(model.player.queue.current().unwrap().id, "test:2");
    assert_eq!(model.player.queue.tracks.len(), 1);
    let _ = model.player_action(Player::Key(MediaKey::Previous));
    assert_eq!(model.player.queue.current(), Some(&track(1)));
}

#[tokio::test]
async fn manual_picks_interrupt_then_resume_a_playlist_even_after_navigation() {
    let (_temp, mut model) = search();
    model.catalog.page = Page::Playlist(1, "list".into());
    let _ = model.player_action(Player::Play(1));
    model.catalog.page = Page::Favorites;
    model.catalog.tracks = vec![track(8), track(9)];
    let _ = model.player_action(Player::Append(0));
    let _ = model.player_action(Player::Next(1));
    let _ = model.navigate(Page::Queue);
    for id in ["9", "8", "2", "3", "4"] {
        assert!(model.can_skip(true));
        assert_eq!(
            queue::upcoming(&model.player.queue, &model.providers)
                .unwrap()
                .source_id,
            id
        );
        let _ = model.player_action(Player::Key(MediaKey::Next));
        assert_eq!(model.player.queue.current().unwrap().source_id, id);
    }
    assert!(!model.can_skip(true));
    for id in ["3", "2", "8", "9", "1"] {
        let _ = model.player_action(Player::Key(MediaKey::Previous));
        assert_eq!(model.player.queue.current().unwrap().source_id, id);
    }
}

#[tokio::test]
async fn selecting_a_queue_row_replaces_home_for_preload_next_and_end() {
    let (_temp, mut model, _) = playing();
    model.config.smart_queue = false;
    model.catalog.page = Page::Home;
    model.catalog.tracks = vec![track(4), track(5)];
    let _ = model.player_action(Player::Play(0));
    let _ = model.update(Message::Navigate(Page::Queue));
    assert!(model.player.queue.context.is_some());
    let _ = model.update(Message::Player(Player::Play(4)));
    assert_eq!(model.player.queue.current(), Some(&track(3)));
    assert_eq!(model.player.queue.upcoming(true), Some(&track(0)));
    assert!(model.player.queue.context.is_none());
    assert!(model.player.catalog_list.is_none());

    model.player.active = true;
    model.player.playing = true;
    let _ = model.audio(model.native.revision(), PlaybackEvent::Started(60_000));
    assert!(model.player.ahead.matches(&track(0)));
    let _ = model.audio(model.native.revision(), PlaybackEvent::Ended);
    assert_eq!(model.player.queue.current(), Some(&track(0)));
    for id in [4, 1, 2, 3, 0] {
        let _ = model.player_action(Player::Key(MediaKey::Next));
        assert_eq!(model.player.queue.current(), Some(&track(id)));
    }
    assert_eq!(model.player.queue.tracks, [0, 4, 1, 2, 3].map(track));
}

#[tokio::test]
async fn resuming_the_current_row_from_queue_preserves_position_and_leaves_home() {
    use futures::StreamExt;
    use iced_runtime::{Action::Output, task::into_stream};

    let (_temp, mut model, _) = playing();
    model.config.preload_next = false;
    model.player.queue.tracks.truncate(1);
    model
        .player
        .queue
        .play_from(Queue::restore(vec![track(0), track(5)], 0), None, false);
    model.player.position = 15_000;
    let snapshot = model.player.queue.snapshot(Clone::clone);
    model.db.save_playback(snapshot, 0).await.unwrap();
    let _ = model.update(Message::Navigate(Page::Queue));
    for (playing, next) in [(false, 5), (true, 0)] {
        let task = model.player_action(Player::Play(0));
        assert_eq!(model.player.is_playing(), playing);
        assert_eq!(model.player.position, 15_000);
        assert_eq!(model.player.queue.upcoming(true), Some(&track(next)));
        let Some(Output(Message::Saved(result))) = into_stream(task).unwrap().next().await else {
            panic!("missing playback checkpoint");
        };
        result.unwrap();
        let _ = model.saved(Ok(()));
        let (restored, position) = model.db.playback(false).await.unwrap();
        assert_eq!(position, 15_000);
        assert_eq!(restored.context.is_none(), playing);
    }
    assert!(!model.can_skip(true));
}

#[tokio::test]
async fn queue_selection_leaves_smart_continuation_and_explicit_repeat_in_control() {
    let (_temp, mut model, _) = playing();
    model.catalog.tracks = vec![track(0), track(5)];
    let _ = model.player_action(Player::Play(0));
    model.config.smart_queue = true;
    let _ = model.player_action(Player::SelectQueued(3));
    assert!(model.player.queue.upcoming(true).is_none());
    model.player.active = true;
    model.player.playing = true;
    let _ = model.audio(model.native.revision(), PlaybackEvent::Started(60_000));
    let _ = model.audio(model.native.revision(), PlaybackEvent::Ended);
    assert!(model.player.searching());
    let ticket = model.player.continuation.ticket;
    let _ = model.suggested(ticket, Ok(vec![track(6)]));
    assert_eq!(model.player.queue.current(), Some(&track(6)));

    let _ = model.preference(preferences::Action::SmartQueue(false));
    assert_eq!(model.player.queue.upcoming(true), Some(&track(0)));
    let _ = model.player_action(Player::Repeat);
    let _ = model.player_action(Player::SelectQueued(2));
    assert_eq!(model.player.queue.upcoming(true), Some(&track(2)));
}

#[tokio::test]
async fn end_and_preload_use_the_same_source_and_respect_repeat_one() {
    let (_temp, mut model) = search();
    model.config.smart_queue = true;
    model.config.preload_next = true;
    model.config.auto_advance = true;
    model.player.active = true;
    model.player.playing = true;
    model.player.recorded = true;
    model.player.position = 58_000;
    let _ = model.prefetch();
    assert!(model.player.ahead.matches(&track(2)));
    assert!(!model.player.searching());
    model.player.queue.repeat = Repeat::One;
    assert!(model.step_queue(true, true));
    assert_eq!(model.player.queue.current(), Some(&track(1)));
    model.player.queue.repeat = Repeat::Off;
    let _ = model.audio(model.native.revision(), PlaybackEvent::Ended);
    assert_eq!(model.player.queue.current().unwrap().id, "test:2");
    assert!(model.player.starting());
}

#[tokio::test]
async fn provider_search_is_scoped_but_global_playback_can_cross_services() {
    let (_temp, mut model) = search();
    model
        .providers
        .register(TestProvider("other", Arc::default()))
        .unwrap();
    let mut other = track(6);
    other.provider = "other".into();
    other.id = "other:6".into();
    model.catalog.tracks = vec![track(1), other.clone(), track(3)];
    model.catalog.page = Page::Search(SearchQuery {
        text: "song".into(),
        scope: Scope {
            provider: Some("test"),
            kind: None,
        },
    });
    let _ = model.player_action(Player::Play(0));
    let _ = model.player_action(Player::Key(MediaKey::Next));
    assert_eq!(model.player.queue.current(), Some(&track(3)));
    let _ = model.update(Message::Remote(
        model.catalog.generation,
        0,
        "other",
        Ok(catalog::Matches::Tracks(vec![track(7)])),
    ));
    assert!(!model.can_skip(true));

    model.catalog.page = Page::Search("song".into());
    let _ = model.player_action(Player::Play(0));
    let _ = model.player_action(Player::Key(MediaKey::Next));
    assert_eq!(model.player.queue.current(), Some(&other));
    assert_eq!(model.player.queue.tracks.len(), 1);
}

#[tokio::test]
async fn search_defers_a_request_queued_before_play_and_clear_resets_both_lists() {
    let (_temp, mut model) = search();
    let _ = model.player_action(Player::Clear);
    let _ = model.player_action(Player::Append(4));
    let _ = model.player_action(Player::Play(0));
    assert_eq!(model.player.queue.upcoming(true), Some(&track(1)));
    let _ = model.player_action(Player::Key(MediaKey::Next));
    assert_eq!(model.player.queue.current(), Some(&track(1)));
    assert_eq!(model.player.queue.upcoming(true).unwrap().id, "test:2");
    assert_eq!(model.player.queue.tracks, [track(1), track(4)]);
    let _ = model.player_action(Player::Clear);
    assert!(!model.can_skip(true));
    assert!(!model.can_skip(false));
    assert!(model.player.queue.context.is_none());
}

#[tokio::test]
async fn removing_the_last_manual_track_resumes_the_catalog_without_restarting_it() {
    let (_temp, mut model) = search();
    let _ = model.player_action(Player::Next(4));
    let _ = model.player_action(Player::Key(MediaKey::Next));
    let _ = model.player_action(Player::Remove(model.player.queue.index));
    assert_eq!(model.player.queue.current().unwrap().source_id, "2");
    assert_eq!(model.player.queue.upcoming(true), Some(&track(3)));
    assert!(model.player.starting());
    assert!(!model.player.queue.tracks.contains(&track(4)));
}

#[tokio::test]
async fn unavailable_rows_are_skipped_even_when_playback_is_paused() {
    let (_temp, mut model) = search();
    model.catalog.tracks[2].provider = "offline".into();
    let _ = model.player_action(Player::Play(1));
    let _ = model.player_action(Player::Key(MediaKey::Pause));
    let _ = model.player_action(Player::Key(MediaKey::Next));
    assert_eq!(model.player.queue.current(), Some(&track(3)));
    assert!(!model.player.starting() && !model.player.playing);
    let _ = model.player_action(Player::Key(MediaKey::Previous));
    assert_eq!(model.player.queue.current(), Some(&track(1)));
}

#[tokio::test]
async fn pending_suggestions_yield_to_late_results_and_manual_additions() {
    let (_temp, mut model) = search();
    let _ = model.player_action(Player::Play(4));
    model.config.smart_queue = true;
    model.config.auto_advance = true;
    model.player.active = true;
    model.player.playing = true;
    model.player.recorded = true;
    let _ = model.audio(model.native.revision(), PlaybackEvent::Ended);
    assert!(model.player.searching());
    let ticket = model.player.continuation.ticket;
    let _ = model.update(Message::Remote(
        model.catalog.generation,
        0,
        "test",
        Ok(catalog::Matches::Tracks(vec![track(5), track(6)])),
    ));
    let _ = model.suggested(ticket, Ok(vec![track(9)]));
    assert_eq!(model.player.queue.current(), Some(&track(5)));
    assert_eq!(model.player.queue.upcoming(true), Some(&track(6)));
    assert!(!model.player.searching());
    let _ = model.player_action(Player::Append(0));
    assert_eq!(model.player.queue.upcoming(true), Some(&track(6)));
    let _ = model.player_action(Player::Next(0));
    assert_eq!(model.player.queue.upcoming(true), Some(&track(0)));
}
