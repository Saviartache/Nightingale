use super::*;
use crate::platform::desktop::SUPER_MINI_SIZE;
use uikit::keyboard::{self, Modifiers};

fn light(renderer: &Renderer, model: &Model, window: &chrome::Window, area: Size, x: f32) -> Msg {
    let panel = crate::app::ui::frame(window, view(model, window));
    let point = Point::new(frame::INSET + x, frame::INSET + 14.0);
    let (_, captured, messages) = interact(
        renderer,
        panel.into(),
        Target("window control", Some(point)),
        Button::Left,
        frame::outer(area),
    );
    assert!(captured);
    let [message]: [_; 1] = messages.try_into().expect("single window action");
    message
}

#[tokio::test]
async fn grain_stays_subtle_and_consistent_in_both_mini_modes() {
    let mut renderer = renderer().await;
    let (_temp, model) = model();
    let (mut window, _) = opened(MINI_SIZE);
    let theme = uikit::ThemeType::Dark.to_iced_theme();
    let mut contrast = |window: &chrome::Window, size| {
        let frame = render::snapshot(&mut renderer, view(&model, window), size, &theme, 1);
        // Empty strip between the track labels and the clock in both layouts.
        let samples = (180..216).map(|x| frame[(x, 12)][1]);
        samples.clone().max().unwrap() - samples.min().unwrap()
    };
    let regular = contrast(&window, MINI_SIZE);
    let _ = window.toggle_super_mini();
    mini_fold::advance(&mut window, 200);
    let _ = window.update(chrome::Action::Resized(frame::outer(SUPER_MINI_SIZE)));
    let compact = contrast(&window, SUPER_MINI_SIZE);
    let limit = if cfg!(windows) { 8 } else { 18 };
    for spread in [regular, compact] {
        assert!((1..=limit).contains(&spread), "grain contrast = {spread}");
    }
    assert!(regular.abs_diff(compact) <= 1);
}

#[tokio::test]
async fn alt_click_minimizes_the_window_and_only_affects_the_yellow_control() {
    let renderer = renderer().await;
    let (_temp, model) = model();
    let (mut window, area) = opened(MINI_SIZE);
    let dot = |window: &chrome::Window, x| light(&renderer, &model, window, area, x);
    let send = |window: &mut chrome::Window, event| {
        let msg = chrome::event(event, uikit::event::Status::Ignored, window.id().unwrap());
        if let Some(Msg::Window(action)) = msg {
            let _ = window.update(action);
        }
    };
    let modifiers = |keys| Event::Keyboard(keyboard::Event::ModifiersChanged(keys));
    send(&mut window, modifiers(Modifiers::ALT));
    assert!(matches!(dot(&window, 16.0), Msg::Close));
    assert!(matches!(
        dot(&window, 36.0),
        Msg::Window(chrome::Action::Minimize)
    ));
    for event in [
        modifiers(Modifiers::empty()),
        Event::Window(uikit::window::Event::Unfocused),
    ] {
        send(&mut window, modifiers(Modifiers::ALT));
        send(&mut window, event);
        assert!(matches!(
            dot(&window, 36.0),
            Msg::MiniAction(Action::SuperMini)
        ));
    }
}

#[tokio::test]
async fn album_controls_close_or_collapse_without_interrupting_playback() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    model.player.queue.tracks = vec![remote_track(); 2];
    model.player.position = 15_000;
    model.player.playing = true;
    let (mut window, area) = opened(MINI_SIZE);
    let dot = |x| light(&renderer, &model, &window, area, x);
    assert!(matches!(dot(16.0), Msg::Close));
    let yellow = dot(36.0);
    assert!(matches!(yellow, Msg::MiniAction(Action::SuperMini)));
    let _ = model.mini_update(&mut window, yellow);
    assert!(window.panels.super_mini());
    mini_fold::advance(&mut window, 200);
    let _ = window.update(chrome::Action::Resized(frame::outer(SUPER_MINI_SIZE)));
    let hit = |target: Target<'_>| press(&renderer, &model, &window, SUPER_MINI_SIZE, target).1;
    for (symbol, key) in [
        (icons::SKIP_PREVIOUS, MediaKey::Previous),
        (icons::PAUSE, MediaKey::Toggle),
        (icons::SKIP_NEXT, MediaKey::Next),
    ] {
        let name = symbol.to_string();
        let msg = hit(Target(&name, None));
        assert!(matches!(msg, Msg::Player(Player::Key(k)) if k == key));
    }
    let restore = hit(Target("cover", Some(Point::new(15.0, 15.0))));
    let _ = model.mini_update(&mut window, restore);
    assert!(!window.panels.super_mini());
    mini_fold::advance(&mut window, 200);
    let _ = window.update(chrome::Action::Resized(frame::outer(area)));
    assert!(model.player.playing);
    assert_eq!(model.player.position, 15_000);
}

#[tokio::test]
async fn artist_click_restores_global_search_without_dragging_or_changing_playback() {
    let renderer = renderer().await;
    for (area, name) in [
        (MINI_SIZE, "Автор"),
        (SUPER_MINI_SIZE, "Автор"),
        (MINI_SIZE, "Другой"),
    ] {
        let (_temp, mut model) = model();
        for artist in ["Автор", "Другой"] {
            let mut track = remote_track();
            track.id.push_str(artist);
            track.artist = artist.into();
            model.player.queue.push(track);
        }
        model.player.playing = true;
        model.player.position = 15_000;
        let (mut window, _) = opened(MINI_SIZE);
        if area == SUPER_MINI_SIZE {
            let _ = window.toggle_super_mini();
            mini_fold::advance(&mut window, 200);
            let _ = window.update(chrome::Action::Resized(frame::outer(area)));
        }
        let (_, message) = press(&renderer, &model, &window, area, Target(name, None));
        let _ = model.mini_update(&mut window, message);
        assert!(!window.mini);
        assert_eq!(model.catalog.query, name);
        assert!(model.catalog.target() == &Page::Search(name.into()));
        assert!(model.player.playing);
        assert_eq!(model.player.queue.index, 0);
        assert_eq!(model.player.position, 15_000);
    }
}

#[tokio::test]
async fn badge_cycles_recorded_bitrate_frequency_and_both() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    let mut track = remote_track();
    track.format = "mp3".into();
    model.player.queue.push(track);
    model.mini.waveform.bitrate_kbps = Some(128);
    model.mini.waveform.sample_rate_hz = Some(44_100);
    let (mut window, area) = opened(MINI_MIN_SIZE);
    for value in ["128", "44 кГц", "128/44", "128"] {
        let (_, toggle) = press(&renderer, &model, &window, area, Target(value, None));
        let _ = model.mini_update(&mut window, toggle);
    }
    model.config.language = crate::i18n::Language::En;
    let (_, toggle) = press(&renderer, &model, &window, area, Target("44 kHz", None));
    assert!(matches!(toggle, Msg::MiniAction(Action::CycleBadge)));
    let (_, toggle) = press(&renderer, &model, &window, area, Target("MP3", None));
    assert!(matches!(toggle, Msg::MiniAction(Action::CycleBadge)));
}

#[tokio::test]
async fn animated_waveform_settles_without_requesting_idle_frames() {
    use uikit::window::RedrawRequest::{NextFrame, Wait};

    let mut renderer = renderer().await;
    let (_temp, mut model) = model();
    model.player.queue.push(remote_track());
    model.player.duration = 90_000;
    model.mini.waveform.peaks = Arc::from([1.0, 0.25, 0.0, 0.8]);
    let (window, area) = opened(MINI_SIZE);
    let frames = render::snapshots(
        &mut renderer,
        view(&model, &window),
        area,
        &uikit::Theme::Light,
        1,
        [0, 40, 150, 400].map(|ms| (ms, Cursor::Unavailable)),
    );
    assert_eq!(
        frames.each_ref().map(|(_, request)| *request),
        [NextFrame, NextFrame, Wait, Wait]
    );
    assert!(frames[0].0 != frames[1].0);
    assert!(frames[1].0 != frames[2].0);
    assert!(frames[2].0 == frames[3].0);
}

#[tokio::test]
async fn traffic_lights_fade_over_the_cover_and_reverse_without_jumping() {
    use uikit::tokens::traffic;
    use uikit::window::RedrawRequest::{NextFrame, Wait};

    let mut renderer = renderer().await;
    let (_temp, mut model) = model();
    let mut track = remote_track();
    track.title = "Glow".into();
    model.artwork.set_test_preview(&track);
    model.player.queue.push(track);
    let (window, area) = opened(MINI_SIZE);
    let inset = frame::INSET;
    let cover = Cursor::Available(Point::new(inset + 36.0, inset + 45.0));
    let title = Cursor::Available(Point::new(inset + 80.0, inset + 18.0));
    let panel = crate::app::ui::frame(&window, view(&model, &window));
    let frames = render::snapshots(
        &mut renderer,
        panel.into(),
        frame::outer(area),
        &uikit::Theme::Light,
        1,
        [
            (0, Cursor::Unavailable),
            (10, cover),
            (90, cover),
            (210, cover),
            (220, title),
            (300, title),
            (300, cover),
            (500, cover),
            (510, Cursor::Unavailable),
            (710, Cursor::Unavailable),
        ],
    );
    assert_eq!(
        frames.each_ref().map(|(_, request)| *request),
        [
            Wait, NextFrame, NextFrame, Wait, NextFrame, NextFrame, NextFrame, Wait, NextFrame,
            Wait
        ]
    );
    for (x, color) in [(16, traffic::CLOSE), (36, traffic::MINIMIZE)] {
        let distance = frames.each_ref().map(|(frame, _)| {
            frame[(x + inset as u32, 14 + inset as u32)]
                .0
                .into_iter()
                .zip(color.into_rgba8())
                .map(|(actual, expected)| actual.abs_diff(expected))
                .max()
                .unwrap()
        });
        let [off, enter, rise, on, leave, fade, rev, back, lost, end] = distance;
        assert!(off > 3 && on <= 3 && back <= 3, "x={x}: {distance:?}");
        assert_eq!([enter, end], [off; 2]);
        assert_eq!([leave, lost], [on; 2]);
        assert!(on < rise && rise < off, "x={x}: {distance:?}");
        assert!(on < fade && fade < off, "x={x}: {distance:?}");
        assert!(fade.abs_diff(rev) <= 1, "x={x}: {distance:?}");
    }
}
