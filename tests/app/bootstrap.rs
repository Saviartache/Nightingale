use super::*;
use crate::core::PlaybackSource;
use crate::core::engine::PlaybackEvent;
use crate::platform::MediaKey;
use futures::StreamExt;
use iced_runtime::{Action::Output, task::into_stream};
use std::time::Duration;

const CURRENT: &str = "https://example.org/current.mp3";

fn playing() -> (tempfile::TempDir, Model) {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let (mut model, _) = Arc::new(Bootstrap::isolated(storage).unwrap())
        .start()
        .unwrap();
    let current = model.providers.track_link(CURRENT).unwrap();
    let previous = model
        .providers
        .track_link("https://example.org/previous.mp3")
        .unwrap();
    let next = model
        .providers
        .track_link("https://example.org/next.mp3")
        .unwrap();
    model.player.queue = Queue::restore(vec![current.clone(), previous, current, next], 2);
    model.player.active = true;
    model.player.playing = true;
    model.player.position = 12_345;
    let _ = model.audio(model.native.revision(), PlaybackEvent::Started(60_000));
    (temp, model)
}

async fn restart(mut model: Model) -> (Model, Task<Message>) {
    let storage = model.storage.clone();
    model.saving.stopped = true;
    let mut exit = into_stream(model.update(Message::Close)).unwrap();
    let Some(Output(Message::Exit(result))) = exit.next().await else {
        panic!("missing shutdown result");
    };
    result.unwrap();
    drop(model);
    Bootstrap::isolated(storage)
        .unwrap()
        .restore()
        .await
        .unwrap()
        .start()
        .unwrap()
}

#[tokio::test]
async fn restart_reopens_the_playing_slot_at_its_saved_position() {
    for position in [12_345, 0] {
        let (_temp, mut model) = playing();
        model.player.position = position;
        let (mut model, startup) = restart(model).await;
        assert_eq!(model.player.queue.tracks.len(), 3);
        assert_eq!(model.player.queue.index, 1);
        assert_eq!(model.player.position, position);
        assert!(model.player.starting());
        let mut actions = into_stream(startup).unwrap();
        let (ticket, source) = tokio::time::timeout(Duration::from_secs(3), async {
            while let Some(action) = actions.next().await {
                if let Output(Message::Resolved(ticket, result)) = action {
                    return (ticket, result.unwrap());
                }
            }
            panic!("missing playback request")
        })
        .await
        .unwrap();
        assert_eq!(source, PlaybackSource::Direct("direct", CURRENT.into()));
        let _ = model.player_action(Player::Key(MediaKey::Pause));
        let _ = model.resolved(ticket, Ok(source));
        assert!(!model.player.starting() && !model.player.active);
        assert_eq!(model.player.position, position);
    }
}

#[tokio::test]
async fn restart_preserves_pause_until_play() {
    let (_temp, mut model) = playing();
    model.player.playing = false;
    let (mut model, _startup) = restart(model).await;
    assert_eq!(model.player.queue.tracks.len(), 3);
    assert_eq!(model.player.queue.index, 1);
    assert!(!model.player.starting() && !model.player.active);
    let _ = model.player_action(Player::Key(MediaKey::Play));
    assert!(model.player.starting());
    assert_eq!(model.player.position, 12_345);
}

#[tokio::test]
async fn restart_uses_the_local_copy_without_another_history_entry() {
    let (temp, mut model) = playing();
    let path = temp.path().join("song.wav");
    std::fs::write(&path, crate::library::tests::wav()).unwrap();
    let track = crate::library::import(&model.storage, &model.db, path)
        .await
        .unwrap();
    model.player.queue = Queue::restore(vec![track], 0);
    model.player.position = 4;
    model.config.volume = 0.0;
    let (mut model, _startup) = restart(model).await;
    assert!(model.player.active && model.player.playing);
    assert!(!model.player.streaming);
    assert_eq!(model.player.position, 4);
    let revision = model.native.revision();
    assert_ne!(revision, 0);
    assert_eq!(model.audio(revision, PlaybackEvent::Started(8)).units(), 0);
}

#[tokio::test]
async fn disabled_queue_restoration_prevents_restart() {
    let (_temp, mut model) = playing();
    model.config.restore_queue = false;
    let (model, _startup) = restart(model).await;
    assert!(model.player.queue.tracks.is_empty());
    assert!(!model.player.starting() && !model.player.active);
}
