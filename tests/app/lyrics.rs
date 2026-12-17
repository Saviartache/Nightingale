use super::*;
use crate::app::{Bootstrap, Message, Page, Storage};
use uikit::widgets::media::lyrics::Action;

fn track(title: &str, artist: &str) -> Track {
    Track {
        id: "1".into(),
        title: title.into(),
        artist: artist.into(),
        ..Track::default()
    }
}

fn song() -> Arc<Song> {
    Arc::new(Song {
        title: "Stars".into(),
        artist: "Artist".into(),
        url: "https://genius.com/Artist-stars-lyrics".into(),
        lyrics: "[Verse]\nOne\nTwo".into(),
    })
}

#[test]
fn video_credits_override_the_channel_but_not_track_versions() {
    let mut video = track("Artist — Stars", "Music Channel");
    video.provider = "youtube".into();
    assert_eq!(credits(&video), ("Stars", "Artist"));
    let album = track("Stars - Live", "Artist");
    assert_eq!(credits(&album), ("Stars - Live", "Artist"));
    assert_eq!(credits(&track("Artist - Stars", "")), ("Stars", "Artist"));
}

#[tokio::test]
async fn late_results_cannot_replace_the_current_song_or_survive_an_empty_queue() {
    let mut state = State::default();
    let client = crate::network::client().unwrap();
    let first = track("Stars", "Artist");
    let edited = track("Stars", "Other");
    assert!(state.sync(&client, None, false).is_none());
    let _first = state.sync(&client, Some(&first), false).unwrap();
    let old = state.ticket;
    assert!(state.sync(&client, Some(&first), true).is_none());
    let _new = state.sync(&client, Some(&edited), true).unwrap();
    state.loaded(old, Ok(Some(song())));
    assert!(matches!(state.status, Status::Loading(_)));
    let cancelled = state.ticket;
    assert!(state.sync(&client, None, false).is_none());
    state.loaded(cancelled, Ok(Some(song())));
    assert!(matches!(state.status, Status::Idle));
    let _retry = state.sync(&client, Some(&first), true).unwrap();
    state.loaded(state.ticket, Ok(Some(song())));
    assert!(matches!(state.status, Status::Ready(_)));
    assert!(state.sync(&client, Some(&first), false).is_none());
    assert!(matches!(state.status, Status::Ready(_)));
    assert!(state.sync(&client, None, false).is_none());
    assert!(matches!(state.status, Status::Idle));
}

#[test]
fn clock_tracks_speed_pause_buffering_and_backward_seeks_without_running_ahead() {
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);
    let mut clock = clock::Clock::default();
    clock.sync(3_000, 100, start);
    assert_eq!(clock.at(at(75)), 3_075);
    clock.sync(3_000, 200, at(75));
    assert_eq!(clock.at(at(100)), 3_125);
    clock.sync(3_000, 0, at(100));
    assert_eq!(clock.at(at(900)), 3_125);
    assert!(!clock.advancing(3_125));
    clock.sync(3_000, 100, at(900));
    assert_eq!(clock.at(at(950)), 3_175);
    assert_eq!(clock.at(at(2_000)), 3_250);
    assert!(!clock.advancing(3_250));
    clock.sync(100, 50, at(2_000));
    assert_eq!(clock.at(at(2_100)), 150);
}

#[test]
fn clock_absorbs_early_and_late_audio_blocks_without_jumping_or_accumulating_drift() {
    let start = Instant::now();
    for speed in [50, 100, 200] {
        let at = |ms: u64| start + Duration::from_millis(ms * 100 / u64::from(speed));
        let mut clock = clock::Clock::default();
        clock.sync(1_000, speed, start);
        clock.sync(1_250, speed, at(226));
        assert_eq!(clock.at(at(226)), 1_226);
        assert!((1_327..1_350).contains(&clock.at(at(326))));
        assert_eq!(clock.at(at(476)), 1_500);

        assert_eq!(clock.at(at(500)), 1_524);
        clock.sync(1_500, speed, at(500));
        assert_eq!(clock.at(at(500)), 1_524);
        assert!((1_600..1_624).contains(&clock.at(at(600))));
        assert_eq!(clock.at(at(750)), 1_750);
        clock.sync(1_750, speed, at(750));
        let stalled = clock.at(at(5_000));
        assert!((2_000..=2_032).contains(&stalled));
        assert!(!clock.advancing(stalled));
    }
}

#[test]
fn clock_snaps_on_large_discontinuities_and_freezes_mid_correction() {
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);
    let mut clock = clock::Clock::default();
    clock.sync(1_000, 100, start);
    clock.sync(1_250, 100, at(230));
    let paused = clock.at(at(300));
    clock.sync(1_250, 0, at(300));
    assert_eq!(clock.at(at(900)), paused);
    clock.sync(1_250, 100, at(900));
    assert_eq!(clock.at(at(920)), paused + 20);
    clock.sync(1_500, 100, at(930));
    assert_eq!(clock.at(at(930)), 1_500);
    clock.sync(30_000, 100, at(960));
    assert_eq!(clock.at(at(960)), 30_000);
    clock.sync(100, 100, at(970));
    assert_eq!(clock.at(at(970)), 100);
}

#[tokio::test]
async fn untagged_local_filenames_are_not_sent_during_background_lookup() {
    let client = crate::network::client().unwrap();
    for provider in [LOCAL_LIBRARY, DIRECT_LINK] {
        let mut state = State::default();
        let mut file = track("Private - Recording", "");
        file.provider = provider.into();
        assert!(state.sync(&client, Some(&file), false).is_none());
        assert!(matches!(state.status, Status::Idle));
        assert!(state.sync(&client, Some(&file), true).is_some());
        state.loaded(state.ticket, Ok(None));
        assert!(state.sync(&client, Some(&file), false).is_none());
        assert!(matches!(state.status, Status::Missing));
        file.title = "Another private file".into();
        assert!(state.sync(&client, Some(&file), true).is_none());
        assert!(matches!(state.status, Status::Idle));
    }
}

#[tokio::test]
async fn background_lookup_disables_missing_lyrics_and_rechecks_after_a_track_change() {
    let temp = tempfile::tempdir().unwrap();
    let boot = Bootstrap::isolated(Storage::at(temp.path().join("store")).unwrap()).unwrap();
    let (mut model, _) = Arc::new(boot).start().unwrap();
    let mut window = chrome::Window::default();
    assert!(!model.lyrics_enabled(false));
    model.player.queue.push(track("Stars", "Artist"));
    let _first = model.sync_lyrics(&mut window).unwrap();
    assert!(!model.lyrics_enabled(false));
    model.lyrics.loaded(model.lyrics.ticket, Ok(None));
    assert!(model.sync_lyrics(&mut window).is_none());
    assert!(!model.lyrics_enabled(false));
    let _ = model.update(Message::ToggleLyrics);
    assert!(!model.catalog.lyrics_open);
    model.player.queue.tracks[0].title = "Second".into();
    let _second = model.sync_lyrics(&mut window).unwrap();
    model.lyrics.loaded(model.lyrics.ticket, Ok(Some(song())));
    assert!(model.lyrics_enabled(false));
    assert!(model.sync_lyrics(&mut window).is_none());
    let _ = model.update(Message::ToggleLyrics);
    model.player.duration = 90_000;
    let _timing = model.sync_lyrics(&mut window).unwrap();
    let ticket = model.lyrics.ticket;
    model
        .lyrics
        .timed(ticket, 90_000, Some(Arc::from([5_000, 20_000])));
    model.player.position = 22_000;
    assert!(model.sync_lyrics(&mut window).is_none());
    assert_eq!(model.lyrics_cue(&song()).current, Some(1));
    model.player.position = 2_000;
    assert!(model.sync_lyrics(&mut window).is_none());
    assert_eq!(model.lyrics_cue(&song()).current, None);
    model.player.queue.tracks[0].title = "Third".into();
    let _third = model.sync_lyrics(&mut window).unwrap();
    model.lyrics.loaded(model.lyrics.ticket, Ok(None));
    let _ = model.sync_lyrics(&mut window);
    assert!(!model.catalog.lyrics_open && !model.lyrics_enabled(false));
}

#[tokio::test]
async fn manual_reading_survives_late_cues_and_seeks_until_resumed_or_the_song_changes() {
    let temp = tempfile::tempdir().unwrap();
    let boot = Bootstrap::isolated(Storage::at(temp.path().join("store")).unwrap()).unwrap();
    let (mut model, _) = Arc::new(boot).start().unwrap();
    let mut window = chrome::Window::default();
    model.player.queue.push(track("Stars", "Artist"));
    let _search = model.sync_lyrics(&mut window).unwrap();
    let ticket = model.lyrics.ticket;
    model.lyrics.loaded(ticket, Ok(Some(song())));
    let _ = model.update(Message::ToggleLyrics);
    model.player.duration = 146_000;
    model.player.position = 120_000;
    let _timing = model.sync_lyrics(&mut window).unwrap();
    assert_eq!(model.lyrics_cue(&song()).current, Some(0));
    let _ = model.update(Message::ReadLyrics(Action::Scroll(1)));
    assert_eq!(model.lyrics.reader.line(), Some(1));
    assert_eq!(model.player.position, 120_000);
    model
        .lyrics
        .timed(ticket, 146_000, Some(Arc::from([5_000, 20_000])));
    model.player.position = 10_000;
    assert!(model.sync_lyrics(&mut window).is_none());
    assert_eq!(model.lyrics.reader.line(), Some(1));
    let _ = model.update(Message::ReadLyrics(Action::Follow));
    assert_eq!(model.lyrics.reader.line(), None);
    assert_eq!(model.lyrics_cue(&song()).current, Some(0));
    let _ = model.update(Message::ReadLyrics(Action::Scroll(1)));
    model.player.queue.tracks[0].title = "Other track".into();
    let _next = model.sync_lyrics(&mut window).unwrap();
    assert_eq!(model.lyrics.reader.line(), None);
    assert!(!model.lyrics.has_timing());
}

#[tokio::test]
async fn lyrics_replaces_the_catalog_until_dismissed_or_replaced_by_queue() {
    let temp = tempfile::tempdir().unwrap();
    let boot = Bootstrap::isolated(Storage::at(temp.path().join("store")).unwrap()).unwrap();
    let (mut model, _) = Arc::new(boot).start().unwrap();
    model.catalog.first = 40;
    model.player.queue.push(track("Stars", "Artist"));
    let _ = model.update(Message::ToggleLyrics);
    assert!(model.catalog.lyrics_open);
    let _ = model.update(Message::Escape);
    assert!(!model.catalog.lyrics_open);
    assert_eq!(model.catalog.first, 40);
    let _ = model.update(Message::ToggleLyrics);
    let _ = model.update(Message::Navigate(Page::Queue));
    assert!(model.catalog.page == Page::Queue && !model.catalog.lyrics_open);
    let _ = model.update(Message::ToggleLyrics);
    let _ = model.update(Message::ToggleLyrics);
    assert!(model.catalog.page == Page::Queue && !model.catalog.lyrics_open);
}
