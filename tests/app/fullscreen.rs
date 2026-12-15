use super::*;
use crate::platform::MediaKey;
use crate::plugins::providers::DirectProvider;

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
        iced::Size::new(1024.0, 720.0),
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
async fn expanding_the_player_leaves_window_management_to_the_user() {
    let (_temp, mut app) = player();
    assert_eq!(app.update(Message::Fullscreen).units(), 0);
    assert!(app.model.as_ref().unwrap().fullscreen.open());
    let size = iced::Size::new(1150.0, 770.0);
    let _ = app.update(Message::Window(chrome::Action::Resized(size)));
    let _ = app.update(Message::Window(chrome::Action::Maximized(size, true)));
    assert!(app.window.maximized());
    assert!(app.model.as_ref().unwrap().fullscreen.open());
    let _ = app.update(Message::Escape);
    assert!(!app.model.as_ref().unwrap().fullscreen.open());
    assert!(app.window.maximized());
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
    let _ = app.update(Message::Screen(Action::Panel(Panel::Queue)));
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
    let _ = app.update(Message::Screen(Action::Panel(Panel::Queue)));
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
async fn late_lyrics_cannot_replace_the_new_track_in_the_full_player() {
    let (_temp, mut app) = player();
    let _ = app.update(Message::Fullscreen);
    let _ = app.update(Message::Screen(Action::Panel(Panel::Lyrics)));
    let old = app.model.as_ref().unwrap().fullscreen.generation;
    let _ = app.update(Message::Player(Player::SelectQueued(1)));
    let _ = app.update(Message::Screen(Action::Lyrics(old, Err("stale".into()))));
    let screen = &app.model.as_ref().unwrap().fullscreen;
    assert!(screen.lines.is_none());
    assert!(screen.lyrics.is_some());
    assert!(screen.panel == Panel::Lyrics);
    let _ = app.update(Message::Escape);
    assert!(!app.window.mini);
    assert!(app.model.as_ref().unwrap().fullscreen.lyrics.is_none());
}

#[tokio::test]
async fn mini_player_rejects_panels_during_resize_and_after_track_changes() {
    let (_temp, mut app) = player();
    let _ = app.update(Message::Mini);
    assert_eq!(app.update(Message::Navigate(Page::Queue)).units(), 0);
    assert!(app.model.as_ref().unwrap().catalog.page == Page::Home);
    let _ = app.update(Message::Fullscreen);
    let _ = app.update(Message::Screen(Action::Panel(Panel::Queue)));
    assert!(app.model.as_ref().unwrap().fullscreen.panel == Panel::Artwork);

    let resize = |size| Message::Window(chrome::Action::Resized(size));
    let _ = app.update(resize(crate::platform::desktop::MINI_SIZE));
    assert!(app.window.mini_layout);
    let _ = app.update(Message::Screen(Action::Panel(Panel::Lyrics)));
    let _ = app.update(Message::Player(Player::SelectQueued(1)));
    let _ = app.update(resize(crate::platform::desktop::DEFAULT_SIZE));
    let _ = app.update(Message::Screen(Action::Panel(Panel::Queue)));
    let model = app.model.as_ref().unwrap();
    assert!(model.fullscreen.open());
    assert!(model.fullscreen.panel == Panel::Artwork);
    assert!(model.fullscreen.lyrics.is_none());
    assert_eq!(
        model.fullscreen.visible_tracks(&model.player.queue).len(),
        0
    );
    assert_eq!(model.player.queue.index, 1);
    let _ = app.update(Message::Escape);
    assert!(app.window.mini);
    let _ = app.update(Message::Mini);
    let _ = app.update(Message::Fullscreen);
    let _ = app.update(Message::Screen(Action::Panel(Panel::Queue)));
    assert!(app.model.as_ref().unwrap().fullscreen.panel == Panel::Queue);
}

#[cfg(feature = "youtube")]
#[tokio::test]
async fn mini_player_cannot_start_video_for_a_supported_track() {
    let (_temp, mut app) = player();
    let model = app.model.as_mut().unwrap();
    model.player.queue.tracks[0] = model
        .providers
        .track_link("https://youtu.be/0123456789A")
        .unwrap();
    assert!(model.video_available());
    let _ = app.update(Message::Mini);
    let _ = app.update(Message::Fullscreen);
    assert_eq!(app.update(Message::Screen(Action::Video)).units(), 0);
    assert!(!app.model.as_ref().unwrap().fullscreen.video.enabled());
}
