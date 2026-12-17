use super::*;
use crate::app::fullscreen::Action;
use crate::app::lyrics::Status;
use crate::i18n::Language;
use crate::lyrics::Song;
use uikit::mouse::ScrollDelta;
use uikit::widgets::media::lyrics::Action as Read;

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
    let mut track = remote_track();
    track.title = "Stars".into();
    track.artist = "Example".into();
    model.player.queue.push(track);
    let _ = model.update(Msg::Navigate(Page::Queue));
    let _ = model.update(Msg::ToggleLyrics);
    model.lyrics.status = Status::Ready(Arc::new(Song {
        title: "Stars (Genius alias)".into(),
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
            assert!(!has(lang.lyrics()) && has("Stars"));
            let panel = super::super::lyrics::view(&model, uikit::widgets::media::Scale::Large);
            let header = render::labels(&renderer, panel, AREA);
            assert!(header.0.iter().any(|(s, _)| s == "Stars"));
            assert!(!header.0.iter().any(|(s, _)| s == "Example" || s == "·"));
            assert!(!has("Stars (Genius alias)"));
            assert!(has("First line") && has("Second line"));
            assert!(!has("Verse") && !has("Chorus"));
            assert!(!has("1 / 1") && !has(&icons::PLAYLIST_REMOVE.to_string()));
            let (_, messages) = click(&renderer, view(&model, &window), "Genius", Button::Left);
            assert!(matches!(messages.as_slice(), [Msg::OpenLyrics]));
        }
    }
}

#[tokio::test]
async fn wheel_and_trackpad_move_the_lyrics_without_seeking_or_showing_a_fake_sync_action() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    let window = chrome::Window::default();
    model.player.queue.push(remote_track());
    model.player.position = 123_000;
    let _ = model.update(Msg::ToggleLyrics);
    model.lyrics.status = Status::Ready(Arc::new(Song {
        title: "Stars".into(),
        artist: "Example".into(),
        lyrics: "First\nSecond\nThird\nFourth\nFifth\nLast".into(),
        url: "https://genius.com/Example-stars-lyrics".into(),
    }));
    let mut messages = Vec::new();
    {
        let mut panel = view(&model, &window);
        let mut tree = Tree::new(panel.as_widget());
        let widget = panel.as_widget_mut();
        let node = widget.layout(&mut tree, &renderer, &Limits::new(Size::ZERO, AREA));
        let layout = Layout::new(&node);
        let mut target = Target("First", None);
        widget.operate(&mut tree, layout, &renderer, &mut target);
        let first = target.1.unwrap();
        let mut next = Target("Second", None);
        widget.operate(&mut tree, layout, &renderer, &mut next);
        let step = next.1.unwrap().y - first.y;
        let fraction = ScrollDelta::Pixels {
            x: 0.,
            y: -0.6 * step,
        };
        let cursor = Cursor::Available(first);
        for delta in [
            ScrollDelta::Lines { x: 0., y: 1. },
            ScrollDelta::Lines { x: 0., y: -1. },
            fraction,
            fraction,
        ] {
            let mut shell = Shell::new(&mut messages);
            widget.update(
                &mut tree,
                &Event::Mouse(Mouse::WheelScrolled { delta }),
                layout,
                cursor,
                &renderer,
                &mut clipboard::Null,
                &mut shell,
                &node.bounds(),
            );
            assert!(shell.is_event_captured());
        }
    }
    assert_eq!(messages.len(), 2);
    for msg in messages {
        assert!(matches!(msg, Msg::ReadLyrics(Read::Scroll(1))));
        let _ = model.update(msg);
    }
    assert_eq!(model.lyrics.reader.line(), Some(2));
    assert_eq!(model.player.position, 123_000);
    let labels = render::labels(&renderer, view(&model, &window), AREA);
    let follow = glyph::REFRESH.to_string();
    assert!(!labels.0.iter().any(|(s, _)| s == &follow));
    let (_, events) = click(
        &renderer,
        view(&model, &window),
        &glyph::CHEVRON_UP.to_string(),
        Button::Left,
    );
    assert!(matches!(
        events.as_slice(),
        [Msg::ReadLyrics(Read::Scroll(-1))]
    ));
}

#[tokio::test]
async fn manual_lyrics_show_the_final_frame_on_the_first_draw() {
    use uikit::widgets::media::Scale;
    use uikit::{Theme, window::RedrawRequest};

    let mut renderer = renderer().await;
    let (_temp, mut model) = model();
    let mut track = remote_track();
    track.title = "Поезд".into();
    track.artist = "Пример".into();
    model.player.queue.push(track);
    let lyrics = (0..100)
        .map(|i| format!("Строка {i} с текстом песни"))
        .collect::<Vec<_>>()
        .join("\n");
    model.lyrics.status = Status::Ready(Arc::new(Song {
        title: "Поезд".into(),
        artist: "Пример".into(),
        lyrics: lyrics.as_str().into(),
        url: "https://genius.com/example-lyrics".into(),
    }));
    let size = Size::new(480., 560.);
    let _ = model.update(Msg::ReadLyrics(Read::Scroll(50)));
    let panel = super::super::lyrics::view(&model, Scale::Large);
    let before = render::snapshot(&mut renderer, panel, size, &Theme::Dark, 1);
    let _ = model.update(Msg::ReadLyrics(Read::Scroll(1)));
    let panel = super::super::lyrics::view(&model, Scale::Large);
    let [(first, request), (later, next)] = render::snapshots(
        &mut renderer,
        panel,
        size,
        &Theme::Dark,
        1,
        [(0, Cursor::Unavailable), (500, Cursor::Unavailable)],
    );
    assert!(first != before);
    assert!(first == later);
    assert_eq!([request, next], [RedrawRequest::Wait; 2]);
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
