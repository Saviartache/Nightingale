use super::control::navigate;
use super::*;
use crate::Client;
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
fn client_restores_queue_paused_and_persists_controls_without_audio_device() {
    let dir = tempfile::tempdir().unwrap();
    let client = Client::open(dir.path().into()).unwrap();
    assert!(!client.send("search".into(), "x".repeat(16_385), 0));
    assert!(client.send("preset".into(), Preset::Jazz.to_string(), 0));
    assert!(client.send("speed".into(), String::new(), 201));
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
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
    let storage = Storage::at(dir.path().into()).unwrap();
    assert_eq!(storage.config().unwrap().equalizer.preset, Preset::Jazz);
}
