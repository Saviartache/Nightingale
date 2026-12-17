use super::*;
use crate::app::fullscreen::Action;
use crate::app::lyrics::Status;
use crate::i18n::Language;
use crate::lyrics::Song;

#[tokio::test]
async fn unavailable_lyrics_ignore_clicks_in_every_player_size() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    let mut window = chrome::Window::default();
    let symbol = icons::LYRICS.to_string();
    let disabled = |model: &Model, window: &chrome::Window, size| {
        let (_, _, messages) = interact(
            &renderer,
            view(model, window),
            Target(&symbol, None),
            Button::Left,
            size,
        );
        assert!(messages.is_empty());
    };
    disabled(&model, &window, AREA);
    model.player.queue.push(remote_track());
    model.lyrics.status = Status::Missing;
    disabled(&model, &window, AREA);
    let _ = model.update(Msg::Fullscreen);
    disabled(&model, &window, AREA);
    disabled(&model, &window, Size::new(700., 500.));
    let _ = model.update(Msg::Screen(Action::ToggleLyrics));
    assert!(!model.fullscreen.lyrics_open());
    let _ = model.update(Msg::Fullscreen);
    window.mini_layout = true;
    disabled(&model, &window, crate::platform::desktop::MINI_SIZE);
    assert!(window.panels.queue_open());
}

#[tokio::test]
async fn lyrics_and_queue_do_not_share_content_and_genius_opens_the_source() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    let window = chrome::Window::default();
    model.player.queue.push(remote_track());
    let _ = model.update(Msg::Navigate(Page::Queue));
    let _ = model.update(Msg::ToggleLyrics);
    model.lyrics.status = Status::Ready(Arc::new(Song {
        title: "Stars".into(),
        artist: "Example".into(),
        lyrics: "[Verse]\nFirst line\nSecond line\n\n[Chorus]\nLast line".into(),
        url: "https://genius.com/Example-stars-lyrics".into(),
    }));
    for expanded in [false, true] {
        if expanded {
            let _ = model.update(Msg::Fullscreen);
            let _ = model.update(Msg::Screen(Action::ToggleLyrics));
        }
        for lang in Language::ALL {
            model.config.language = lang;
            let labels = render::labels(&renderer, view(&model, &window), AREA);
            let has = |label: &str| labels.0.iter().any(|(s, _)| s == label);
            assert!(has(lang.lyrics()) && has("Stars") && has("Example"));
            assert!(has("First line") && has("Second line"));
            assert!(!has("Verse") && !has("Chorus"));
            assert!(!has("1 / 1") && !has(&icons::PLAYLIST_REMOVE.to_string()));
            let (_, messages) = click(&renderer, view(&model, &window), "Genius", Button::Left);
            assert!(matches!(messages.as_slice(), [Msg::OpenLyrics]));
        }
    }
}

#[tokio::test]
async fn failed_and_empty_results_offer_a_retry_without_interrupting_audio() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    let mut window = chrome::Window::default();
    model.player.queue.push(remote_track());
    model.player.playing = true;
    let _ = model.update(Msg::ToggleLyrics);
    let lang = model.config.language;
    for (status, message) in [
        (Status::Missing, lang.lyrics_missing()),
        (Status::Failed, lang.lyrics_failed()),
    ] {
        model.lyrics.status = status;
        let labels = render::labels(&renderer, view(&model, &window), AREA);
        assert!(labels.0.iter().any(|(s, _)| s == message));
        let (_, events) = click(
            &renderer,
            view(&model, &window),
            lang.retry_lyrics(),
            Button::Left,
        );
        assert!(matches!(events.as_slice(), [Msg::RetryLyrics]));
        let _ = model.update(Msg::RetryLyrics);
        assert!(model.sync_lyrics(&mut window).is_some());
        assert!(model.player.playing && matches!(model.lyrics.status, Status::Loading(_)));
    }
}

#[tokio::test]
async fn narrow_player_keeps_all_buttons_clickable_with_local_and_remote_sources() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    let mut track = remote_track();
    track.local_path = Some("track.flac".into());
    model.player.queue.push(track);
    let area = Size::new(900.0, 570.0);
    let mut x = 0.0;
    for symbol in [
        glyph::LINK,
        glyph::FILE,
        icons::VOLUME_HIGH,
        icons::QUEUE,
        icons::LYRICS,
        icons::ARROW_COLLAPSE,
    ] {
        let (point, captured, events) = interact(
            &renderer,
            super::super::player::bar(&model),
            Target(&symbol.to_string(), None),
            Button::Left,
            Size::new(area.width - uikit::layout::gap::LG * 2.0, area.height),
        );
        assert!(
            captured && events.len() == 1 && point.x > x,
            "{symbol} at {point:?}"
        );
        x = point.x;
    }
}
