use super::*;
use crate::plugins::providers::DirectProvider;
use std::sync::Arc;

fn isolated() -> (tempfile::TempDir, Model, Task<Message>) {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let boot = Bootstrap::isolated(storage).unwrap();
    let (model, startup) = Arc::new(boot).start().unwrap();
    (temp, model, startup)
}

#[tokio::test]
async fn login_registration_is_only_changed_by_one_explicit_request_at_a_time() {
    let (_temp, mut model, _startup) = isolated();
    assert_eq!(model.preference(Action::Autostart(true)).units(), 0);
    let _ = model.preference(Action::Checked(Ok(false)));
    assert_eq!(model.preference(Action::Autostart(false)).units(), 0);
    // Drop the future without polling so the actual login settings stay untouched.
    assert_eq!(model.preference(Action::Autostart(true)).units(), 1);
    assert_eq!(model.preference(Action::Autostart(true)).units(), 0);
    let _ = model.preference(Action::Checked(Err("Запись недоступна".into())));
    assert!(matches!(model.preferences, State::Unavailable(_)));
    assert_eq!(model.preference(Action::Retry).units(), 1);
}

#[tokio::test]
async fn queue_persistence_can_be_disabled_and_resumed_without_changing_the_queue() {
    let (_temp, mut model, _startup) = isolated();
    let track = DirectProvider::track("https://example.org/song.wav").unwrap();
    model.player.queue.push(track);
    let _ = model.preference(Action::RestoreQueue(false));
    assert_eq!(model.save(true).units(), 0);
    assert_eq!(model.save(false).units(), 0);
    assert_eq!(model.preference(Action::RestoreQueue(true)).units(), 1);
    assert_eq!(model.player.queue.tracks.len(), 1);
}

#[tokio::test]
async fn settings_messages_update_only_the_selected_preferences() {
    let (_temp, mut model, _startup) = isolated();
    for action in [
        Action::StartMini(true),
        Action::RestoreQueue(false),
        Action::RecordHistory(false),
        Action::ShowArtwork(false),
        Action::PreloadNext(false),
        Action::AutoAdvance(false),
        Action::AskQuality(false),
        #[cfg(feature = "youtube")]
        Action::YouTubePlayer(false),
        #[cfg(feature = "youtube")]
        Action::AutoFfmpeg(false),
    ] {
        let _ = model.update(Message::Preference(action));
    }
    let config = &model.config;
    assert!(config.start_mini);
    assert!(!config.record_history && !config.restore_queue && !config.show_artwork);
    assert!(!config.preload_next && !config.auto_advance && !config.ask_quality);
    #[cfg(feature = "youtube")]
    assert!(!config.auto_ffmpeg && !config.youtube_player);
    assert_eq!(config.download_limit, Config::default().download_limit);
    assert_eq!(model.load_art().units(), 0);
}

#[tokio::test]
async fn hidden_navigation_and_providers_are_applied_at_startup() {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let mut config = storage.config().unwrap();
    config.disabled_providers.insert("direct".into());
    config.hidden_sidebar.insert("home".into());
    storage.save_config(&config).unwrap();
    let boot = Bootstrap::isolated(storage).unwrap();
    let (mut model, _startup) = Arc::new(boot).start().unwrap();
    assert!(matches!(model.catalog.page, Page::Library));
    assert!(model.providers.find("direct").is_none());
    for id in [
        "library",
        "favorites",
        "history",
        "queue",
        "downloads",
        "downloaded",
        "services",
        "playlists",
        "settings",
    ] {
        let _ = model.update(Message::Sidebar(id, false));
    }
    assert!(matches!(model.start_page(), Page::Settings));
    let _ = model.update(Message::ResetSidebar);
    assert!(matches!(model.start_page(), Page::Home));
    assert!(model.providers.find("direct").is_none());
}

#[tokio::test]
async fn disabling_a_service_stops_a_stream_and_preserves_playing_local_copies() {
    let (_temp, mut model, _startup) = isolated();
    let track = DirectProvider::track("https://example.org/song.wav").unwrap();
    model.player.queue.push(track);
    model.player.active = true;
    model.player.streaming = true;
    let _ = model.update(Message::Provider("direct", false));
    assert!(!model.player.active);
    assert!(model.providers.find("direct").is_none());
    assert!(model.config.disabled_providers.contains("direct"));
    let _ = model.update(Message::Provider("direct", true));
    assert!(model.providers.find("direct").is_some());
    model.player.queue.tracks[0].local_path = Some("music/song.wav".into());
    model.player.active = true;
    let _ = model.update(Message::Provider("direct", false));
    assert!(model.player.active);
    assert!(model.providers.find("direct").is_none());
    let _ = model.update(Message::Provider("local", false));
    assert!(model.providers.local().is_ok());
}
