#[path = "obs/server.rs"]
mod integration;

use super::*;
use crate::app::Bootstrap;
use crate::core::{Track, queue::Queue};
use crate::storage::Storage;
use futures::StreamExt;
use iced_runtime::{Action::Output, task::into_stream};
use serde_json::{Value, json};
use std::sync::Arc;

fn player() -> (tempfile::TempDir, Model) {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let (mut model, _) = Arc::new(Bootstrap::isolated(storage).unwrap())
        .start()
        .unwrap();
    let track = Track {
        id: "private-id".into(),
        source_id: "https://example.org/song?token=private".into(),
        local_path: Some("music/private.mp3".into()),
        artwork: Some("artwork/private.jpg".into()),
        title: "Test <script>\nSong".into(),
        artist: "Example".into(),
        album: "Album".into(),
        provider: "direct".into(),
        quality: "320 kbps · 44100 Hz".into(),
        format: "mp3".into(),
        favorite: true,
        duration_ms: 240_000,
    };
    model.player = crate::app::Playback::restore(Queue::restore(vec![track], 0), 0);
    (temp, model)
}

async fn load_cover(model: &mut Model) {
    model
        .db
        .store_artwork_preview("artwork/private.jpg".into(), [255, 0, 0, 255].repeat(64))
        .await
        .unwrap();
    let mut tasks = into_stream(model.load_art()).unwrap();
    let Some(Output(Message::Art(art))) = tasks.next().await else {
        panic!("no cached artwork");
    };
    let _ = model.artwork_loaded(art);
}

#[test]
fn custom_markup_round_trips_and_invalid_controls_are_rejected() {
    let defaults = style::defaults();
    let mut custom = defaults.clone();
    custom.insert("customHtml".into(), json!(true));
    custom.insert("html".into(), json!("<strong>{{title}}</strong>"));
    custom.insert("css".into(), json!("strong { color: var(--accent) }"));
    let bytes = serde_json::to_vec(&custom).unwrap();
    assert_eq!(style::parse(&bytes), Some(custom));
    for (name, value) in [
        ("anchor", json!("middle")),
        ("background", json!("red")),
        ("titleWeight", json!(150)),
        ("opacity", json!(101)),
        ("width", json!(2.5)),
        ("autoAccent", json!("true")),
        ("css", json!("x".repeat(32769))),
        ("html", json!("x".repeat(32769))),
        ("url", json!("https://example.org")),
    ] {
        let mut settings = defaults.clone();
        settings.insert(name.to_owned(), value);
        assert!(style::parse(&serde_json::to_vec(&settings).unwrap()).is_none());
    }
    assert!(style::parse(b"{}").is_none());
}

#[tokio::test]
async fn failed_start_can_retry_and_a_late_result_cannot_reopen_a_disabled_server() {
    let (_temp, mut model) = player();
    let tasks = model.set_obs_enabled(true);
    assert!(model.config.obs_enabled);
    assert!(matches!(model.obs, State::Starting(_)));
    let _ = model.obs_event(Event::Failed);
    assert!(model.obs.failed());
    assert_eq!(model.set_obs_enabled(true).units(), 1);
    assert_eq!(model.set_obs_enabled(true).units(), 0);
    let _ = model.set_obs_enabled(false);
    let _ = model.obs_event(Event::Ready { style_error: false });
    assert!(!model.obs.running());
    assert_eq!(model.obs_event(Event::Closed).units(), 0);
    assert!(matches!(model.obs, State::Off));
    assert!(!model.config.obs_enabled);
    drop(tasks);
}

#[tokio::test]
async fn disabled_toggle_is_saved_immediately_and_blocks_startup() {
    let (_temp, mut model) = player();
    model.config.obs_enabled = true;
    model.storage.save_config(&model.config).unwrap();
    assert_eq!(model.start_obs().units(), 1);
    let mut saving = into_stream(model.set_obs_enabled(false)).unwrap();
    assert!(matches!(
        saving.next().await,
        Some(Output(Message::ConfigSaved(Ok(()))))
    ));
    assert!(!model.storage.config().unwrap().obs_enabled);
    assert_eq!(model.start_obs().units(), 0);
}

#[tokio::test]
async fn rapid_reenable_waits_until_old_listener_closes() {
    let (_temp, mut model) = player();
    let _ = model.set_obs_enabled(true);
    let _ = model.obs_event(Event::Ready { style_error: false });
    assert!(model.obs.running());
    let _ = model.set_obs_enabled(false);
    assert_eq!(model.set_obs_enabled(true).units(), 0);
    assert!(matches!(model.obs, State::Stopping));
    assert_eq!(model.obs_event(Event::Closed).units(), 1);
    assert!(matches!(model.obs, State::Starting(_)));
}

#[tokio::test]
async fn broadcasts_only_public_metadata_and_follows_playback() {
    let (_temp, mut model) = player();
    let mut snapshot = Snapshot::new(&model);
    let data = serde_json::to_value(&snapshot).unwrap();
    assert_eq!(data["state"], "stopped");
    assert_eq!(data["track"]["title"], "Test <script>\nSong");
    assert_eq!(data["track"]["bitrate_kbps"], 320);
    assert_eq!(data["track"]["sample_rate_hz"], 44100);
    assert_eq!(data["track"]["cover"], Value::Null);
    assert!(!data.to_string().contains("private"));
    assert!(!snapshot.update(&model));

    model.player.active = true;
    model.player.playing = true;
    model.player.speed = 125;
    model.player.position = 5_000;
    model.player.duration = 241_123;
    assert!(snapshot.update(&model));
    let data = json!(snapshot);
    assert_eq!(data["state"], "playing");
    assert_eq!(data["speed"], 1.25);
    assert_eq!(data["position_ms"], 5_000);
    assert_eq!(data["duration_ms"], 241_123);
    model.player.playing = false;
    model.player.queue.tracks[0].favorite = false;
    assert!(snapshot.update(&model));
    assert_eq!(json!(snapshot)["state"], "paused");
    assert_eq!(json!(snapshot)["track"]["favorite"], false);
    model.player.queue.clear();
    assert!(snapshot.update(&model));
    assert_eq!(json!(snapshot)["state"], "idle");
    assert_eq!(json!(snapshot)["track"], Value::Null);
    assert_eq!(json!(snapshot)["duration_ms"], 0);
}
