use super::*;
use crate::platform::MediaKey;
use crate::plugins::providers::DirectProvider;
use std::sync::Arc;

fn player() -> (tempfile::TempDir, App) {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let boot = Bootstrap::isolated(storage).unwrap();
    let (mut model, _) = Arc::new(boot).start().unwrap();
    for i in 0..200 {
        let url = format!("https://example.org/song-{i}.wav");
        model
            .player
            .queue
            .push(DirectProvider::track(&url).unwrap());
    }
    let mut window = chrome::Window::default();
    let _ = window.update(chrome::Action::Open(
        window::Id::unique(),
        uikit::Size::new(1024.0, 720.0),
    ));
    let app = App {
        appearance: Appearance::load(Some(temp.path().to_owned())),
        window,
        tray: None,
        model: Some(Box::new(model)),
        failure: None,
    };
    (temp, app)
}

#[tokio::test]
async fn lyrics_and_queue_share_a_single_sidebar_and_follow_the_current_track() {
    let (_temp, mut app) = player();
    let lyrics = Message::Screen(Action::ToggleLyrics);
    let queue = Message::Screen(Action::ToggleQueue);
    assert_eq!(app.update(lyrics.clone()).units(), 0);
    let _ = app.update(Message::Fullscreen);
    let _ = app.update(queue.clone());
    assert!(app.update(lyrics.clone()).units() > 0);
    let model = app.model.as_ref().unwrap();
    assert!(model.fullscreen.lyrics_open() && !model.fullscreen.queue_open());
    assert_eq!(
        model.fullscreen.visible_tracks(&model.player.queue).len(),
        0
    );
    assert_eq!(app.update(Message::Screen(Action::Scroll(5, 1))).units(), 0);
    let _ = app.update(Message::Player(Player::SelectQueued(175)));
    let _ = app.update(queue);
    let screen = &app.model.as_ref().unwrap().fullscreen;
    assert!(screen.queue_open() && !screen.lyrics_open() && screen.range(200).contains(&175));
    let _ = app.update(lyrics.clone());
    let _ = app.update(lyrics.clone());
    assert!(!app.model.as_ref().unwrap().fullscreen.sidebar_open());
    let _ = app.update(lyrics);
    let _ = app.update(Message::Screen(Action::ToggleEffects));
    let screen = &app.model.as_ref().unwrap().fullscreen;
    assert!(screen.effects_open && !screen.sidebar_open());
}

#[tokio::test]
async fn expanding_the_player_leaves_window_management_to_the_user() {
    let (_temp, mut app) = player();
    assert_eq!(app.update(Message::Fullscreen).units(), 0);
    assert!(app.model.as_ref().unwrap().fullscreen.open());
    let size = uikit::Size::new(1150.0, 770.0);
    let _ = app.update(Message::Window(chrome::Action::Resized(size)));
    let _ = app.update(Message::Window(chrome::Action::Maximized(size, true)));
    assert!(app.window.maximized());
    assert!(app.model.as_ref().unwrap().fullscreen.open());
    let _ = app.update(Message::Escape);
    assert!(!app.model.as_ref().unwrap().fullscreen.open());
    assert!(app.window.maximized());
}

#[tokio::test]
async fn escape_leaves_the_expanded_player_before_native_fullscreen() {
    let (_temp, mut app) = player();
    let _ = app.update(Message::Window(chrome::Action::ToggleFullscreen));
    assert!(app.window.in_fullscreen());
    let _ = app.update(Message::Fullscreen);
    let _ = app.update(Message::Escape);
    assert!(!app.model.as_ref().unwrap().fullscreen.open());
    assert!(app.window.in_fullscreen());
    let _ = app.update(Message::Dialog(Some(Dialog::Link)));
    assert!(app.model.as_ref().unwrap().dialog.is_some());
    let _ = app.update(Message::Escape);
    assert!(app.model.as_ref().unwrap().dialog.is_none());
    assert!(app.window.in_fullscreen());

    use futures::StreamExt;
    use iced_runtime::{Action::Window, task::into_stream, window::Action::SetMode};
    let mut exit = into_stream(app.update(Message::Escape)).unwrap();
    assert!(matches!(
        exit.next().await,
        Some(Window(SetMode(_, window::Mode::Windowed)))
    ));
}

#[tokio::test]
async fn effects_replace_the_queue_or_equalizer_and_escape_closes_them_first() {
    let (_temp, mut app) = player();
    let effects = Message::Screen(Action::ToggleEffects);
    let _ = app.update(effects.clone());
    assert!(!app.model.as_ref().unwrap().fullscreen.effects_open);
    let _ = app.update(Message::Fullscreen);
    let _ = app.update(Message::Screen(Action::ToggleQueue));
    let _ = app.update(effects.clone());
    let screen = &app.model.as_ref().unwrap().fullscreen;
    assert!(screen.effects_open && !screen.queue_open());
    let _ = app.update(Message::Screen(Action::ToggleQueue));
    let screen = &app.model.as_ref().unwrap().fullscreen;
    assert!(screen.queue_open() && !screen.effects_open);

    let _ = app.update(effects.clone());
    let _ = app.update(Message::Equalizer(equalizer::Action::Toggle));
    let model = app.model.as_ref().unwrap();
    assert!(model.equalizer_focus.is_some() && !model.fullscreen.effects_open);
    let _ = app.update(effects);
    let model = app.model.as_ref().unwrap();
    assert!(model.fullscreen.effects_open && model.equalizer_focus.is_none());
    let _ = app.update(Message::Escape);
    let screen = &app.model.as_ref().unwrap().fullscreen;
    assert!(screen.open() && !screen.effects_open);
    let _ = app.update(Message::Escape);
    assert!(!app.model.as_ref().unwrap().fullscreen.open());
}

#[tokio::test]
async fn leaving_fullscreen_resets_the_effects_panel_and_shutdown_saves_the_mix() {
    use futures::StreamExt;
    use iced_runtime::{Action::Output, task::into_stream};

    let (_temp, mut app) = player();
    let _ = app.update(Message::Fullscreen);
    let _ = app.update(Message::Screen(Action::ToggleEffects));
    let original = app.model.as_ref().unwrap().config.pixel_grid;
    let mut grid = original;
    grid.effects.bloom = 0.6;
    grid.effects.echo = 0.2;
    let change = Message::Preference(preferences::Action::PixelGrid(grid));
    let timer = app.update(change);
    assert_eq!(timer.units(), 1);
    let _ = app.update(Message::Fullscreen);
    let _ = app.update(Message::Fullscreen);
    let model = app.model.as_mut().unwrap();
    assert!(model.fullscreen.open() && !model.fullscreen.effects_open);
    assert_eq!(model.config.pixel_grid, grid);
    assert_eq!(model.storage.config().unwrap().pixel_grid, original);

    // Closing must flush the current mix even if the debounce timer never ran.
    model.saving.stopped = true;
    let mut exit = into_stream(model.update(Message::Close)).unwrap();
    let Some(Output(Message::Exit(result))) = exit.next().await else {
        panic!("missing shutdown result");
    };
    result.unwrap();
    assert_eq!(model.storage.config().unwrap().pixel_grid, grid);
}

#[tokio::test]
async fn hidden_catalog_does_not_schedule_cover_requests() {
    let (_temp, mut app) = player();
    let model = app.model.as_mut().unwrap();
    model.catalog.tracks.push(Track {
        id: "local:unseen".into(),
        artwork: Some(format!("artwork/{:064x}.png", 42)),
        ..Track::default()
    });
    model.fullscreen.reset(model.player.queue.current());
    assert_eq!(model.load_art().units(), 0);
    model.fullscreen.reset(None);
    assert_eq!(model.load_art().units(), 1);
}

#[tokio::test]
async fn queue_panel_is_virtual_and_selects_from_playback_without_replacing_the_catalog() {
    let (_temp, mut app) = player();
    let _ = app.update(Message::Fullscreen);
    let _ = app.update(Message::Screen(Action::ToggleQueue));
    let _ = app.update(Message::Screen(Action::Scroll(190, 10)));
    let model = app.model.as_ref().unwrap();
    assert!(model.fullscreen.open());
    assert_eq!(
        model.fullscreen.visible_tracks(&model.player.queue).len(),
        13
    );
    let _ = app.update(Message::Player(Player::SelectQueued(198)));
    let model = app.model.as_ref().unwrap();
    assert_eq!(model.player.queue.index, 198);
    assert_eq!(model.player.queue.tracks.len(), 200);
    assert!(model.catalog.page == Page::Home);
    assert!(model.fullscreen.range(200).contains(&198));
    let _ = app.update(Message::Escape);
    assert!(!app.model.as_ref().unwrap().fullscreen.open());
}

#[tokio::test]
async fn queue_panel_centers_the_playback_rank_and_loads_covers_in_shuffle_order() {
    let (_temp, mut app) = player();
    let queue = &mut app.model.as_mut().unwrap().player.queue;
    assert!(queue.restore_order((0..200).rev().collect()));
    let _ = app.update(Message::Fullscreen);
    let _ = app.update(Message::Screen(Action::ToggleQueue));
    let model = app.model.as_ref().unwrap();
    let queue = &model.player.queue;
    let visible = model.fullscreen.visible_tracks(queue);
    assert_eq!(visible.len(), INITIAL_ROWS + 3);
    assert_eq!(visible.last().unwrap().id, queue.current().unwrap().id);
    let _ = app.update(Message::Player(Player::Key(MediaKey::Shuffle(false))));
    let model = app.model.as_ref().unwrap();
    assert!(model.fullscreen.range(200).contains(&0));
}

#[tokio::test]
async fn hiding_the_queue_stops_loading_rows_and_reopening_follows_the_current_track() {
    let (_temp, mut app) = player();
    let _ = app.update(Message::Fullscreen);
    let _ = app.update(Message::Screen(Action::ToggleQueue));
    let _ = app.update(Message::Screen(Action::Scroll(90, 12)));
    let _ = app.update(Message::Screen(Action::ToggleQueue));
    assert_eq!(app.update(Message::Screen(Action::Scroll(0, 1))).units(), 0);
    let _ = app.update(Message::Player(Player::SelectQueued(175)));
    let model = app.model.as_ref().unwrap();
    assert!(model.fullscreen.open());
    assert!(!model.fullscreen.queue_open());
    assert_eq!(
        model.fullscreen.visible_tracks(&model.player.queue).len(),
        0
    );
    let _ = app.update(Message::Screen(Action::ToggleQueue));
    let screen = &app.model.as_ref().unwrap().fullscreen;
    assert!(screen.queue_open() && screen.range(200).contains(&175));
    let _ = app.update(Message::Escape);
    let _ = app.update(Message::Fullscreen);
    assert!(!app.model.as_ref().unwrap().fullscreen.queue_open());
}

#[tokio::test]
async fn clearing_the_open_queue_returns_to_the_catalog() {
    let (_temp, mut app) = player();
    let _ = app.update(Message::Fullscreen);
    let _ = app.update(Message::Screen(Action::ToggleQueue));
    let _ = app.update(Message::Player(Player::Clear));
    let model = app.model.as_ref().unwrap();
    assert!(model.player.queue.tracks.is_empty());
    assert!(!model.fullscreen.open() && !model.fullscreen.queue_open());
    assert_eq!(app.update(Message::Screen(Action::ToggleQueue)).units(), 0);
}

#[tokio::test]
async fn mini_player_rejects_fullscreen_and_its_queue_even_during_resize() {
    let (_temp, mut app) = player();
    let assert_blocked = |app: &mut App| {
        assert!(app.window.in_mini_mode());
        assert_eq!(app.update(Message::Fullscreen).units(), 0);
        assert_eq!(app.update(Message::Screen(Action::ToggleQueue)).units(), 0);
        let screen = &app.model.as_ref().unwrap().fullscreen;
        assert!(!screen.open() && !screen.queue_open());
    };
    let _ = app.update(Message::Mini);
    assert_eq!(app.update(Message::Navigate(Page::Queue)).units(), 0);
    assert!(app.model.as_ref().unwrap().catalog.page == Page::Home);
    assert_blocked(&mut app);

    let resize = |size| Message::Window(chrome::Action::Resized(size));
    let _ = app.update(resize(crate::platform::desktop::MINI_SIZE));
    assert!(app.window.mini_layout);
    let _ = app.update(Message::Equalizer(equalizer::Action::Toggle));
    assert_blocked(&mut app);
    assert!(app.model.as_ref().unwrap().equalizer_focus.is_some());
    let _ = app.update(Message::Escape);
    let _ = app.update(Message::Player(Player::SelectQueued(1)));
    let _ = app.update(resize(crate::platform::desktop::DEFAULT_SIZE));
    assert_blocked(&mut app);
    let model = app.model.as_ref().unwrap();
    assert_eq!(
        model.fullscreen.visible_tracks(&model.player.queue).len(),
        0
    );
    assert_eq!(model.player.queue.index, 1);
    let _ = app.update(Message::Escape);
    assert!(app.window.mini);
    let _ = app.update(resize(crate::platform::desktop::MINI_SIZE));
    let _ = app.update(Message::Mini);
    assert_blocked(&mut app);
    let _ = app.update(resize(crate::platform::desktop::DEFAULT_SIZE));
    assert!(!app.window.in_mini_mode());
    let _ = app.update(Message::Fullscreen);
    let _ = app.update(Message::Screen(Action::ToggleQueue));
    assert!(app.model.as_ref().unwrap().fullscreen.queue_open());
}
