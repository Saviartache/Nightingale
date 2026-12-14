use super::*;
use crate::plugins::providers::DirectProvider;
use std::sync::Arc;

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
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let boot = Bootstrap::isolated(storage).unwrap();
    let (mut model, _startup) = Arc::new(boot).start().unwrap();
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
