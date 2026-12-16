#[path = "preferences/plugins.rs"]
mod plugins;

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

#[cfg(feature = "hitmo")]
#[tokio::test]
async fn provider_address_is_validated_applied_to_workers_and_restored_after_restart() {
    let (_temp, mut model, _startup) = isolated();
    let workers = model.providers.clone();
    let url = "https://mirror.example.org";
    let link = format!("{url}/track/123");
    let _ = model.update(Message::Dialog(Some(Dialog::BaseUrl("hitmo", url.into()))));
    for bad in [
        "http://host.example",
        "https://name@host.example",
        "https://host.example/a",
        "https://host.example?key=private",
        "https://127.0.0.1",
        "https://service.local",
        "https://host.example:8080",
        "https://host.example#token",
        "https://user:pw@host.example",
    ] {
        let _ = model.update(Message::Input(Field::BaseUrl, bad.into()));
        let _ = model.update(Message::Preference(Action::ApplyBaseUrl));
        assert!(model.dialog.is_some());
        assert!(model.config.provider_urls.is_empty());
        assert!(workers.track_link(&link).is_err());
    }
    let _ = model.update(Message::Input(Field::BaseUrl, format!("{url}/")));
    let _ = model.update(Message::Preference(Action::ApplyBaseUrl));
    assert_eq!(workers.track_link(&link).unwrap().id, "hitmo:123");
    assert_eq!(model.config.provider_urls["hitmo"], url);
    model.storage.save_config(&model.config).unwrap();
    let boot = Bootstrap::isolated(model.storage.clone()).unwrap();
    let (mut restored, _) = Arc::new(boot).start().unwrap();
    assert!(restored.providers.track_link(&link).is_ok());
    let reset = Dialog::BaseUrl("hitmo", "https://music.hitmo.net".into());
    let _ = restored.update(Message::Dialog(Some(reset)));
    let _ = restored.update(Message::Preference(Action::ApplyBaseUrl));
    assert!(restored.config.provider_urls.is_empty());
    assert!(restored.providers.track_link(&link).is_err());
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
async fn pixel_grid_changes_stay_in_memory_until_preferences_are_saved() {
    let (_temp, mut model, _startup) = isolated();
    let original = model.config.pixel_grid;
    let mut grid = original;
    grid.speed = 0.0;
    grid.glow = 1.5;
    grid.effects.thickness = 1.75;
    grid.effects.spacing = 0.0;
    grid.effects.detail = 0.5;
    grid.effects.prism = 0.75;
    grid.effects.echo = 0.3;
    grid.effects.delay_ms = 250;
    let change = Message::Preference(Action::PixelGrid(grid));
    assert_eq!(model.update(change).units(), 0);
    assert_eq!(model.config.pixel_grid, grid);
    assert_eq!(model.storage.config().unwrap().pixel_grid, original);
    for strength in [f32::NAN, f32::INFINITY, -0.1, 1.1] {
        let mut invalid = grid;
        invalid.effects.prism = strength;
        let _ = model.update(Message::Preference(Action::PixelGrid(invalid)));
        assert_eq!(model.config.pixel_grid, grid);
    }
    let mut invalid = [grid; 3];
    invalid[0].effects.thickness = f32::NAN;
    invalid[1].effects.spacing = f32::NEG_INFINITY;
    invalid[2].effects.detail = f32::INFINITY;
    for rejected in invalid {
        let _ = model.update(Message::Preference(Action::PixelGrid(rejected)));
        assert_eq!(model.config.pixel_grid, grid);
    }
    grid.density = f32::NAN;
    let _ = model.update(Message::Preference(Action::PixelGrid(grid)));
    assert_eq!(model.config.pixel_grid.density, original.density);
    assert_eq!(model.config.pixel_grid.speed, 0.0);
    let _ = model.update(Message::Preference(Action::PixelGrid(PixelGrid::default())));
    assert_eq!(model.config.pixel_grid, original);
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
    ] {
        let _ = model.update(Message::Preference(action));
    }
    let config = &model.config;
    assert!(config.start_mini);
    assert!(!config.record_history && !config.restore_queue && !config.show_artwork);
    assert!(!config.preload_next && !config.auto_advance && !config.ask_quality);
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

#[cfg(feature = "zaycev")]
#[tokio::test]
async fn zaycev_address_survives_restart_while_disabled_and_resets_independently() {
    let (_temp, mut model, _startup) = isolated();
    let address = "https://music.example.org";
    let link = format!("{address}/pages/67170/6717082.shtml");
    let old = "https://zaycev.net/pages/67170/6717082.shtml";
    let track = model.providers.track_link(old).unwrap();
    model
        .config
        .provider_urls
        .insert("other".into(), "https://other.example.org".into());
    let _ = model.update(Message::Provider("zaycev", false));
    let edit = Dialog::BaseUrl("zaycev", address.into());
    let _ = model.update(Message::Dialog(Some(edit)));
    let _ = model.update(Message::Preference(Action::ApplyBaseUrl));
    assert_eq!(model.config.provider_urls["zaycev"], address);
    model.storage.save_config(&model.config).unwrap();
    let boot = Bootstrap::isolated(model.storage.clone()).unwrap();
    let (mut restored, _tasks) = Arc::new(boot).start().unwrap();
    assert!(restored.providers.track_link(&link).is_err());
    let _ = restored.update(Message::Provider("zaycev", true));
    assert_eq!(restored.providers.track_link(&link).unwrap(), track);
    let reset = Dialog::BaseUrl("zaycev", "https://zaycev.net".into());
    let _ = restored.update(Message::Dialog(Some(reset)));
    let _ = restored.update(Message::Preference(Action::ApplyBaseUrl));
    assert!(!restored.config.provider_urls.contains_key("zaycev"));
    assert_eq!(
        restored.config.provider_urls["other"],
        "https://other.example.org"
    );
    assert!(restored.providers.track_link(&link).is_err());
    assert_eq!(restored.providers.track_link(old).unwrap(), track);
}
