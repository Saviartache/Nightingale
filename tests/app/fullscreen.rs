use super::*;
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
async fn late_lyrics_and_window_events_cannot_replace_the_new_track() {
    let (_temp, mut app) = player();
    let _ = app.update(Message::Mini);
    let _ = app.update(Message::Fullscreen);
    let _ = app.update(Message::Screen(Action::Panel(Panel::Lyrics)));
    let old = app.model.as_ref().unwrap().fullscreen.generation;
    let _ = app.update(Message::Player(Player::SelectQueued(1)));
    let _ = app.update(Message::Screen(Action::Lyrics(old, Err("stale".into()))));
    let stale = app.update(Message::Screen(Action::Mode(old, window::Mode::Windowed)));
    assert_eq!(stale.units(), 0);
    let screen = &app.model.as_ref().unwrap().fullscreen;
    assert!(screen.lines.is_none());
    assert!(screen.lyrics.is_some());
    assert!(screen.panel == Panel::Lyrics);
    let _ = app.update(Message::Escape);
    assert!(app.window.mini);
    assert!(app.model.as_ref().unwrap().fullscreen.lyrics.is_none());
}
