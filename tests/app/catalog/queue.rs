use super::{Matches, Message, Page, Service, opened_catalog};
use crate::app::Player;
use crate::core::queue::Repeat;

#[tokio::test]
async fn playing_a_search_result_only_queues_the_selected_track() {
    let (_temp, mut model) = opened_catalog().await;
    let service = Service("test");
    let first = service.track("first");
    let selected = service.track("second");
    let last = service.track("third");
    model.catalog.page = Page::Search("song".into());
    model.catalog.tracks = vec![first.clone(), selected.clone()];

    let _ = model.update(Message::Player(Player::Play(1)));
    let ticket = model.catalog.generation;
    let _ = model.update(Message::Remote(
        ticket,
        0,
        "test",
        Ok(Matches::Tracks(vec![last.clone()])),
    ));
    assert_eq!(model.rows().len(), 3);
    assert_eq!(model.player.queue.current(), Some(&selected));
    assert_eq!(model.player.queue.tracks.len(), 1);
    assert!(model.player.queue.upcoming(true).is_none());

    let _ = model.update(Message::Player(Player::Append(2)));
    let _ = model.update(Message::Player(Player::Next(0)));
    assert_eq!(model.player.queue.tracks, [selected, first, last]);
}

#[tokio::test]
async fn search_play_preserves_the_queue_and_reuses_tracks_already_in_it() {
    let (_temp, mut model) = opened_catalog().await;
    let service = Service("test");
    let current = service.track("current");
    let next = service.track("next");
    let found = service.track("found");
    model.player.queue.push(current.clone());
    model.player.queue.push(next.clone());
    model.player.queue.toggle_shuffle();
    model.player.queue.repeat = Repeat::All;
    model.catalog.page = Page::Search("song".into());
    let ticket = model.catalog.generation;
    let results = vec![found.clone(), service.track("other")];
    let _ = model.update(Message::Remote(
        ticket,
        0,
        "test",
        Ok(Matches::Tracks(results)),
    ));
    assert_eq!(model.player.queue.tracks.len(), 2);

    let _ = model.update(Message::Player(Player::Play(0)));
    let _ = model.update(Message::Player(Player::Play(0)));
    let queue = &model.player.queue;
    assert_eq!(queue.current(), Some(&found));
    assert_eq!(queue.upcoming(true), Some(&next));
    assert_eq!(queue.tracks, [current, next, found]);
    assert_eq!(queue.shuffle_order(), Some([0, 2, 1].as_slice()));
    assert_eq!(queue.repeat, Repeat::All);
}

#[tokio::test]
async fn search_play_keeps_manual_entries_before_and_after_the_selection() {
    let (_temp, mut model) = opened_catalog().await;
    let service = Service("test");
    let current = service.track("current");
    let next = service.track("next");
    let found = service.track("found");
    model.player.queue.push(current.clone());
    model.player.queue.push(next.clone());
    model.catalog.page = Page::Search("song".into());
    model.catalog.tracks = vec![next.clone(), found.clone()];

    let _ = model.update(Message::Player(Player::Play(1)));
    assert_eq!(model.player.queue.current(), Some(&found));
    assert_eq!(model.player.queue.upcoming(true), Some(&next));
    let _ = model.update(Message::Player(Player::Play(0)));
    assert_eq!(model.player.queue.current(), Some(&next));
    assert_eq!(model.player.queue.tracks, [current, found, next]);
}

#[tokio::test]
async fn playing_a_playlist_still_queues_all_rows_at_the_selected_index() {
    let (_temp, mut model) = opened_catalog().await;
    let service = Service("test");
    model.player.queue.push(service.track("old"));
    model.catalog.page = Page::Playlist(1, "list".into());
    model.catalog.tracks = vec![service.track("first"), service.track("second")];

    let _ = model.update(Message::Player(Player::Play(1)));
    assert_eq!(model.player.queue.tracks, model.rows());
    assert_eq!(model.player.queue.index, 1);
}
