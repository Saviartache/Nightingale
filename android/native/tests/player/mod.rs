use super::control::navigate;
use super::*;
use crate::Client;
use nightingale::plugins::providers::DirectProvider;
use nightingale::storage::Storage;
use std::time::Duration;

fn row(id: &str) -> Track {
    Track {
        id: id.into(),
        title: id.into(),
        ..Track::default()
    }
}

#[test]
fn previous_restarts_after_five_seconds_and_wraps_only_with_repeat() {
    let mut queue = Queue::restore(vec![row("a"), row("b")], 1);
    assert!(navigate(&mut queue, false, 5_000, |_| true));
    assert_eq!(queue.index, 1);
    assert!(navigate(&mut queue, false, 4_999, |_| true));
    assert_eq!(queue.index, 0);
    assert!(navigate(&mut queue, false, 1, |_| true));
    assert_eq!(queue.index, 0);
    queue.repeat = Repeat::All;
    assert!(navigate(&mut queue, false, 0, |_| true));
    assert_eq!(queue.index, 1);
    assert!(!navigate(&mut queue, true, 0, |t| t.id == "b"));
}

#[test]
fn client_persists_equalizer_and_rejects_bad_speed_without_audio_device() {
    let dir = tempfile::tempdir().unwrap();
    let client = Client::open(dir.path().into()).unwrap();
    assert!(!client.send("search".into(), "x".repeat(16_385), 0));
    assert!(client.send("preset".into(), Preset::Jazz.to_string(), 0));
    assert!(client.send("speed".into(), String::new(), 201));
    let (tx, rx) = std::sync::mpsc::channel();
    let reader = std::thread::spawn(move || {
        while let Some(data) = client.receive() {
            let event: serde_json::Value = serde_json::from_str(&data).unwrap();
            let finished = event["type"] == "message"
                && event["message"]
                    .as_str()
                    .is_some_and(|s| s.contains("Скорость"));
            tx.send(event).unwrap();
            if finished {
                break;
            }
        }
    });
    let mut saw_preset = false;
    loop {
        let event = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        if event["type"] == "playback" {
            assert_eq!(event["playing"], false);
            assert_eq!(event["speed"], 1.0);
            saw_preset |= event["preset"] == "Джаз";
        }
        if event["type"] == "message" {
            assert!(saw_preset);
            break;
        }
    }
    reader.join().unwrap();
    let storage = Storage::at(dir.path().into()).unwrap();
    assert_eq!(storage.config().unwrap().equalizer.preset, Preset::Jazz);
}

#[tokio::test]
async fn pending_focus_loss_precedes_a_new_play_request() {
    let dir = tempfile::tempdir().unwrap();
    let (events, mut receiver) = mpsc::channel(16);
    let services = Services::new(dir.path().into(), events).unwrap();
    let mut player = Player::open(services).await.unwrap();
    player.queue = Queue::restore(vec![row("a")], 0);
    player.focus(100).unwrap();
    let (controls, commands) = mpsc::channel(1);
    let (_selections, changes) = mpsc::channel(1);
    let (focus, levels) = watch::channel(100);
    focus.send(0).unwrap();
    controls
        .try_send(Command {
            action: "play".into(),
            value: String::new(),
            number: 0,
        })
        .unwrap();
    drop(controls);
    player.run(commands, changes, levels).await;
    let mut states = Vec::new();
    while let Ok(event) = receiver.try_recv() {
        let data: serde_json::Value = serde_json::from_str(&event).unwrap();
        if data["type"] == "playback" {
            states.push(data["loading"].as_bool().unwrap());
        }
    }
    assert_eq!(states, [false, false, true]);
}

#[tokio::test]
async fn failed_checkpoint_retries_the_same_position_without_writing_on_every_tick() {
    let dir = tempfile::tempdir().unwrap();
    let (events, mut receiver) = mpsc::channel(16);
    let services = Services::new(dir.path().into(), events).unwrap();
    let mut player = Player::open(services.clone()).await.unwrap();
    let track = DirectProvider::track("https://example.net/retry.wav").unwrap();
    player.queue = Queue::restore(vec![track.clone()], 0);

    // The slot has not been persisted yet. SQLite will reject a position-only update.
    player.progress(10_000).await;
    player.progress(10_250).await;
    let mut failures = 0;
    while let Ok(event) = receiver.try_recv() {
        let data: serde_json::Value = serde_json::from_str(&event).unwrap();
        failures += usize::from(data["type"] == "message");
    }
    assert_eq!(failures, 1);
    assert!(player.checkpoint().await.is_err());
    services
        .db
        .save_playback(Queue::restore(vec![track], 0), 0)
        .await
        .unwrap();
    player.checkpoint().await.unwrap();
    assert_eq!(services.db.playback(false).await.unwrap().1, 10_250);
}

#[tokio::test]
async fn exhausted_output_retries_leave_the_same_track_paused_without_a_notice() {
    let dir = tempfile::tempdir().unwrap();
    let (events, mut receiver) = mpsc::channel(16);
    let services = Services::new(dir.path().into(), events).unwrap();
    let first = services
        .providers
        .track_link("https://music.youtube.com/watch?v=abcdefghijk")
        .unwrap();
    let next = DirectProvider::track("https://example.net/next.wav").unwrap();
    services
        .db
        .save_playback(Queue::restore(vec![first.clone(), next], 0), 0)
        .await
        .unwrap();
    let mut player = Player::open(services.clone()).await.unwrap();
    player.focus(100).unwrap();
    player.phase = Phase::Playing;
    player.position = 7_500;
    player.recorded = true;

    for (event, loading) in [
        (PlaybackEvent::Buffering(true), true),
        (PlaybackEvent::OutputUnavailable, false),
    ] {
        player.audio(event).await.unwrap();
        player.publish().await;
        let state: serde_json::Value = serde_json::from_str(&receiver.try_recv().unwrap()).unwrap();
        assert_eq!(state["type"], "playback");
        assert_eq!(state["track"]["id"], first.id);
        assert_eq!(state["loading"], loading);
        assert_eq!(state["playing"], false);
        assert_eq!(state["position"], 7_500);
    }
    assert!(player.lookup.is_empty() && player.recorded);
    assert!(receiver.try_recv().is_err());
    assert_eq!(services.db.playback(false).await.unwrap().1, 7_500);
}

#[tokio::test]
async fn playback_errors_are_retried_five_times_at_the_same_position() {
    let dir = tempfile::tempdir().unwrap();
    let (events, _receiver) = mpsc::channel(16);
    let services = Services::new(dir.path().into(), events).unwrap();
    let mut player = Player::open(services).await.unwrap();
    let mut track = row("youtube:abcdefghijk");
    track.provider = "youtube".into();
    track.source_id = "abcdefghijk".into();
    player.queue = Queue::restore(vec![track.clone()], 0);
    player.focus(100).unwrap();
    player.phase = Phase::Playing;
    player.position = 12_345;
    player.recorded = true;
    player.audio(PlaybackEvent::Buffering(true)).await.unwrap();
    assert!(player.phase == Phase::Loading);
    player.audio(PlaybackEvent::Buffering(false)).await.unwrap();
    assert!(player.phase == Phase::Playing);
    for attempt in 1..=Recovery::ATTEMPTS {
        match attempt {
            1 => player.audio(PlaybackEvent::Interrupted).await.unwrap(),
            2 => player.resolved(Err("offline".into())).unwrap(),
            _ => player
                .audio(PlaybackEvent::Failed("broken".into()))
                .await
                .unwrap(),
        }
        assert_eq!(player.recovery.attempt(), attempt);
        assert_eq!(player.lookup.len(), 1);
        assert!(player.phase == Phase::Loading);
        assert_eq!(player.position, 12_345);
        assert!(player.recorded);
        assert_eq!(player.queue.current(), Some(&track));
    }
    assert!(player.audio(PlaybackEvent::Interrupted).await.is_err());
    assert!(player.lookup.is_empty());
    assert!(player.phase == Phase::Idle);
}

#[tokio::test]
async fn player_waits_for_focus_cancels_pending_play_and_restores_queue_paused() {
    let dir = tempfile::tempdir().unwrap();
    let (events, _receiver) = mpsc::channel(16);
    let services = Services::new(dir.path().into(), events).unwrap();
    let mut player = Player::open(services.clone()).await.unwrap();
    let mut first = DirectProvider::track("https://example.net/first.wav").unwrap();
    first.duration_ms = 80_000;
    let second = DirectProvider::track("https://example.net/second.wav").unwrap();
    player
        .select(Selection::Play {
            tracks: vec![first.clone(), second.clone()],
            index: 0,
            append: false,
        })
        .await
        .unwrap();
    assert!(player.phase == Phase::WaitingForFocus);
    assert!(player.lookup.is_empty());
    player.focus(100).unwrap();
    assert_eq!(player.lookup.len(), 1);
    player.focus(0).unwrap();
    assert!(player.lookup.is_empty());
    assert!(player.phase == Phase::Idle);
    let seek = |number| Command {
        action: "seek".into(),
        value: String::new(),
        number,
    };
    player.command(seek(23_000)).await.unwrap();
    assert!(player.command(seek(90_000)).await.is_err());
    drop(player);
    let mut restored = Player::open(services).await.unwrap();
    assert!(restored.phase == Phase::Idle);
    assert_eq!(restored.position, 23_000);
    assert_eq!(restored.queue.current().unwrap().id, first.id);
    assert_eq!(restored.queue.upcoming(false).unwrap().id, second.id);
    restored
        .command(Command {
            action: "next".into(),
            value: String::new(),
            number: 0,
        })
        .await
        .unwrap();
    assert!(restored.phase == Phase::Idle);
    assert_eq!(restored.queue.current().unwrap().id, second.id);
    assert_eq!(restored.position, 0);
}
