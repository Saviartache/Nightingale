use super::*;
use crate::core::queue::Repeat;

fn selection(index: usize) -> (tempfile::TempDir, Model) {
    let (temp, mut model, _) = playing();
    model.config.smart_queue = false;
    model.config.auto_advance = true;
    model.config.preload_next = true;
    model.catalog.page = Page::Search(SearchQuery {
        text: "song".into(),
        scope: Scope {
            provider: Some("test"),
            kind: None,
        },
    });
    model.catalog.tracks = (4..8).map(track).collect();
    let _ = model.player_action(Player::Play(index));
    (temp, model)
}

// Leaves nothing behind the selection, so the search has no queue to fall back to.
fn last_result() -> (tempfile::TempDir, Model) {
    let (temp, mut model) = selection(3);
    while model.player.queue.tracks.len() > 2 {
        model.player.queue.remove(2);
    }
    (temp, model)
}

fn started(model: &mut Model) {
    model.player.active = true;
    model.player.playing = true;
    let _ = model.audio(model.native.revision(), PlaybackEvent::Started(60_000));
}

fn next(model: &mut Model) {
    let _ = model.update(Message::Player(Player::Key(MediaKey::Next)));
}

#[tokio::test]
async fn search_plays_to_its_end_before_the_old_queue_even_after_navigation() {
    let (_temp, mut model) = selection(1);
    started(&mut model);
    assert!(model.player.ahead.matches(&track(6)));
    let _ = model.navigate(Page::Queue);
    next(&mut model);
    assert_eq!(model.player.queue.current(), Some(&track(6)));
    started(&mut model);
    let _ = model.audio(model.native.revision(), PlaybackEvent::Ended);
    assert_eq!(model.player.queue.current(), Some(&track(7)));
    started(&mut model);
    assert!(model.player.ahead.matches(&track(1)));
    for id in [1, 2, 3] {
        let _ = model.audio(model.native.revision(), PlaybackEvent::Ended);
        assert_eq!(model.player.queue.current(), Some(&track(id)));
        assert!(model.player.queue.context.is_none());
        started(&mut model);
    }
    assert_eq!(model.player.queue.tracks, [0, 5, 6, 7, 1, 2, 3].map(track));
    let _ = model.audio(model.native.revision(), PlaybackEvent::Ended);
    assert!(!model.player.active && !model.player.starting());
}

#[tokio::test]
async fn an_album_opened_from_search_plays_before_the_queue_and_repeats_alone() {
    for repeat in [Repeat::Off, Repeat::All] {
        let (_temp, mut model) = selection(0);
        model.player.queue = Queue::restore((0..3).map(track).collect(), 0);
        model.player.queue.repeat = repeat;
        model.catalog.page = Page::Browse(
            "test",
            CatalogItem {
                kind: CatalogKind::Album,
                id: "album".into(),
                title: "Album".into(),
                subtitle: String::new(),
                year: None,
            },
        );
        let _ = model.player_action(Player::Play(2));
        let next_ids = match repeat {
            Repeat::Off => [7, 1, 2],
            _ => [7, 4, 5],
        };
        for id in next_ids {
            started(&mut model);
            let _ = model.audio(model.native.revision(), PlaybackEvent::Ended);
            assert_eq!(model.player.queue.current(), Some(&track(id)));
        }
    }
}

#[tokio::test]
async fn search_reuses_a_pending_selection_without_losing_or_playing_other_requests() {
    let (_temp, mut model) = selection(0);
    model.catalog.page = Page::Search("global".into());
    model.catalog.tracks = vec![track(2), track(5), track(3), track(6)];
    let _ = model.player_action(Player::Play(0));
    for id in [5, 3, 6] {
        started(&mut model);
        next(&mut model);
        assert_eq!(model.player.queue.current(), Some(&track(id)));
    }
    assert_eq!(model.player.queue.tracks, [0, 2, 5, 3, 6, 1].map(track));
    assert_eq!(model.player.queue.upcoming(true), Some(&track(1)));
    let _ = model.player_action(Player::Key(MediaKey::Previous));
    assert_eq!(model.player.queue.current(), Some(&track(3)));
    next(&mut model);
    assert_eq!(model.player.queue.current(), Some(&track(6)));
}

#[tokio::test]
async fn repeat_all_wraps_the_search_without_entering_the_old_queue() {
    let (_temp, mut model) = selection(0);
    model.player.queue.repeat = Repeat::All;
    for id in [5, 6, 7, 4, 5, 6, 7, 4] {
        started(&mut model);
        next(&mut model);
        assert_eq!(model.player.queue.current(), Some(&track(id)));
    }
    assert_eq!(model.player.queue.tracks.len(), 8);
}

#[tokio::test]
async fn next_on_the_last_search_result_stops_without_smart_queue() {
    let (_temp, mut model) = last_result();
    started(&mut model);
    model.player.position = 10_000;
    assert!(model.can_skip(true));
    next(&mut model);
    assert!(!model.player.active && !model.player.starting());
    assert_eq!(model.player.position, 0);
    assert_eq!(model.player.queue.current(), Some(&track(7)));
    assert!(!model.can_skip(true));
}

#[tokio::test]
async fn next_and_end_use_one_smart_lookup_once_the_queue_is_empty() {
    for (manual, preplanned) in [(true, false), (true, true), (false, true)] {
        let (_temp, mut model) = last_result();
        model.config.smart_queue = true;
        model.config.search_artists = false;
        if preplanned {
            model.player.position = 50_000;
        }
        started(&mut model);
        assert_eq!(model.player.searching(), preplanned);
        let revision = model.native.revision();
        if manual {
            assert!(model.can_skip(true));
            next(&mut model);
            assert_ne!(model.native.revision(), revision);
        } else {
            let _ = model.audio(revision, PlaybackEvent::Ended);
        }
        assert!(model.player.searching() && model.player.starting());
        assert!(!model.player.active && !model.player.playing);
        let ticket = model.player.continuation.ticket;
        assert_eq!(ticket, 1);
        next(&mut model);
        let _ = model.audio(revision, PlaybackEvent::Ended);
        let mut other = track(9);
        other.provider = "other".into();
        other.local_path = Some("music/other.flac".into());
        let _ = model.suggested(ticket, Ok(vec![other, track(8)]));
        assert_eq!(model.player.queue.current(), Some(&track(8)));
        assert!(model.player.starting() && !model.player.searching());
        assert!(model.player.queue.upcoming(true).is_none());
    }
}

#[tokio::test]
async fn a_late_search_page_takes_precedence_over_prefetched_recommendations() {
    let (_temp, mut model) = last_result();
    model.config.smart_queue = true;
    model.player.position = 50_000;
    started(&mut model);
    assert!(model.player.searching());
    let ticket = model.player.continuation.ticket;
    let _ = model.suggested(ticket, Ok(vec![track(9), track(8)]));
    assert!(model.player.ahead.matches(&track(9)));
    let _ = model.update(Message::Remote(
        model.catalog.generation,
        0,
        "test",
        Ok(catalog::Matches::Tracks(vec![track(8), track(10)])),
    ));
    assert!(model.player.ahead.matches(&track(8)));
    next(&mut model);
    assert_eq!(model.player.queue.current(), Some(&track(8)));
    assert_eq!(model.player.queue.upcoming(true), Some(&track(10)));
}

#[tokio::test]
async fn a_request_added_during_the_smart_lookup_starts_instead_of_suggestions() {
    let (_temp, mut model) = last_result();
    model.config.smart_queue = true;
    started(&mut model);
    next(&mut model);
    assert!(model.player.searching());
    let ticket = model.player.continuation.ticket;
    model.catalog.page = Page::Favorites;
    model.catalog.tracks = vec![track(8)];
    let _ = model.player_action(Player::Append(0));
    assert_eq!(model.player.queue.current(), Some(&track(8)));
    assert!(model.player.starting() && !model.player.searching());
    let _ = model.suggested(ticket, Ok(vec![track(9)]));
    assert_eq!(model.player.queue.current(), Some(&track(8)));
    assert!(!model.player.queue.tracks.contains(&track(9)));
}
