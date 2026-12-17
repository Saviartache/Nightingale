use super::*;
use crate::app::{Bootstrap, Message, Page, Storage};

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
async fn only_visible_lyrics_load_and_late_results_cannot_replace_the_current_song() {
    let mut state = State::default();
    let client = crate::network::client().unwrap();
    let first = track("Stars", "Artist");
    let edited = track("Stars", "Other");
    assert!(state.sync(&client, None).is_none());
    let _first = state.sync(&client, Some(&first)).unwrap();
    let old = state.ticket;
    assert!(state.sync(&client, Some(&first)).is_none());
    let _new = state.sync(&client, Some(&edited)).unwrap();
    state.loaded(old, Ok(Some(song())));
    assert!(matches!(state.status, Status::Loading(_)));
    let cancelled = state.ticket;
    assert!(state.sync(&client, None).is_none());
    state.loaded(cancelled, Ok(Some(song())));
    assert!(matches!(state.status, Status::Idle));
    let _retry = state.sync(&client, Some(&first)).unwrap();
    state.loaded(state.ticket, Ok(Some(song())));
    assert!(matches!(state.status, Status::Ready(_)));
    assert!(state.sync(&client, None).is_none());
    assert!(state.sync(&client, Some(&first)).is_none());
    assert!(matches!(state.status, Status::Ready(_)));
}

#[tokio::test]
async fn lyrics_replaces_the_catalog_until_dismissed_or_replaced_by_queue() {
    let temp = tempfile::tempdir().unwrap();
    let boot = Bootstrap::isolated(Storage::at(temp.path().join("store")).unwrap()).unwrap();
    let (mut model, _) = Arc::new(boot).start().unwrap();
    model.catalog.first = 40;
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
