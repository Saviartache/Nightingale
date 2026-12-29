use super::{Matches, Message, Page, Service, opened_catalog};
use crate::app::Player;
use crate::core::queue::Repeat;

#[tokio::test]
async fn later_search_results_extend_playback_without_filling_the_editable_queue() {
    let (_temp, mut model) = opened_catalog().await;
    let service = Service::playable(&mut model);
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
    assert_eq!(model.player.queue.upcoming(true), Some(&last));
    let context = model.player.queue.context.as_ref().unwrap();
    assert_eq!(context.list.tracks, model.rows());
    assert_eq!(context.list.index, 1);

    let _ = model.update(Message::Player(Player::Append(2)));
    let _ = model.update(Message::Player(Player::Next(0)));
    assert_eq!(model.player.queue.tracks, [selected, first, last]);
}

#[tokio::test]
async fn search_play_preserves_the_queue_and_reuses_tracks_already_in_it() {
    let (_temp, mut model) = opened_catalog().await;
    let service = Service::playable(&mut model);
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
    assert_eq!(queue.upcoming(true), Some(&service.track("other")));
    assert_eq!(queue.tracks, [current, next, found]);
    assert_eq!(queue.shuffle_order(), Some([0, 2, 1].as_slice()));
    assert_eq!(queue.repeat, Repeat::All);
}

#[tokio::test]
async fn search_play_keeps_manual_entries_before_and_after_the_selection() {
    let (_temp, mut model) = opened_catalog().await;
    let service = Service::playable(&mut model);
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
    assert_eq!(
        model.player.queue.tracks,
        [current.clone(), found.clone(), next.clone()]
    );
    model.player.queue.mark_played();
    let _ = model.update(Message::Player(Player::Play(0)));
    assert_eq!(model.player.queue.upcoming(true), Some(&found));
    assert_eq!(model.player.queue.current(), Some(&next));
    assert_eq!(model.player.queue.tracks, [current, found, next]);
}

#[tokio::test]
async fn playing_a_playlist_keeps_the_manual_queue_and_follows_all_rows_at_the_selection() {
    let (_temp, mut model) = opened_catalog().await;
    let service = Service::playable(&mut model);
    model.player.queue.push(service.track("old"));
    model.catalog.page = Page::Playlist(1, "list".into());
    model.catalog.tracks = vec![service.track("first"), service.track("second")];

    let _ = model.update(Message::Player(Player::Play(1)));
    let queue = &model.player.queue;
    assert_eq!(
        queue.tracks,
        [service.track("old"), service.track("second")]
    );
    let context = queue.context.as_ref().unwrap();
    assert_eq!(context.list.tracks, model.rows());
    assert_eq!(context.list.index, 1);
}

#[cfg(feature = "hitmo")]
#[tokio::test]
async fn hitmo_search_resumes_on_the_next_recording_even_when_titles_match() {
    use crate::app::Field;
    use crate::core::engine::PlaybackEvent;
    use crate::platform::MediaKey;

    let (_temp, mut model) = opened_catalog().await;
    let _ = model.update(Message::Input(Field::Search, "Playingtheangel".into()));
    let _ = model.update(Message::Navigate(Page::Service("hitmo")));
    let ticket = model.catalog.generation;
    let target = model.catalog.target().clone();
    assert_eq!(target.service_id(), Some("hitmo"));
    let data = super::fetch(model.db.clone(), model.providers.clone(), target, 0).await;
    let _ = model.loaded(ticket, data);
    let mut tracks = Vec::new();
    for (id, title) in [
        (9867134, "Химия"),
        (9867135, "Химия"),
        (9867136, "Лобстеры"),
    ] {
        let mut track = model
            .providers
            .track_link(&format!("https://music.hitmo.net/track/{id}"))
            .unwrap();
        track.title = title.into();
        track.artist = "Playingtheangel".into();
        tracks.push(track);
    }
    let _ = model.update(Message::Remote(
        ticket,
        0,
        "hitmo",
        Ok(Matches::Tracks(tracks)),
    ));
    let _ = model.update(Message::Player(Player::Play(0)));
    model.player.active = true;
    model.player.playing = true;
    let _ = model.audio(model.native.revision(), PlaybackEvent::Started(171_000));
    let _ = model.update(Message::Player(Player::Key(MediaKey::Next)));
    let saved = model.player.queue.snapshot(|t| model.providers.bookmark(t));
    model.db.save_playback(saved, 12_345).await.unwrap();
    let (mut queue, position) = model.db.playback(false).await.unwrap();
    assert_eq!(position, 12_345);
    assert_eq!(queue.tracks.len(), 2);
    assert_eq!(queue.current().unwrap().id, "hitmo:9867135");
    assert_eq!(queue.upcoming(true).unwrap().title, "Лобстеры");
    assert!(queue.previous());
    assert_eq!(queue.current().unwrap().id, "hitmo:9867134");
    assert!(queue.advance(false));
    assert_eq!(queue.current().unwrap().id, "hitmo:9867135");
    assert_eq!(queue.context.unwrap().provider.as_deref(), Some("hitmo"));
    let unplayed = model.db.get("hitmo:9867136".into()).await.unwrap();
    assert!(unplayed.is_none());
}
