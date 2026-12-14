use crate::content_blocker::ContentBlocker;
use crate::core::PlaybackSource;
use crate::engine::{Control, NativePlaybackEngine, PlaybackEngine, PlaybackEvent};
use crate::storage::Storage;
use iced::futures::{StreamExt, pin_mut};
use std::time::Duration;

#[tokio::test]
async fn invalid_input_fails_without_audio_hardware_and_worker_recovers() {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().to_owned()).unwrap();
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let blocker = ContentBlocker::new(storage.clone(), client.clone());
    let (engine, events) = NativePlaybackEngine::new(storage, client, blocker).unwrap();
    pin_mut!(events);
    for source in [
        PlaybackSource::Local("music/../config.json".into()),
        PlaybackSource::Local(format!("artwork/{}.png", "0".repeat(64))),
        PlaybackSource::Local(format!("music/{}.mp3", "0".repeat(64))),
        PlaybackSource::Direct("direct", "file:///music/test.mp3".into()),
        PlaybackSource::Direct("direct", "https://user@example.com/song.mp3".into()),
        PlaybackSource::Direct("direct", "http://localhost/test.mp3".into()),
        PlaybackSource::Direct("direct", "https://example.com/song?token=redacted".into()),
    ] {
        engine.play(source, 0, 0.75).unwrap();
        let event = tokio::time::timeout(Duration::from_secs(3), events.next())
            .await
            .unwrap();
        assert!(matches!(event, Some(PlaybackEvent::Failed(_))));
        engine.control(Control::Stop).unwrap();
    }
    engine
        .play(PlaybackSource::Local("invalid".into()), 0, 0.1)
        .unwrap();
    engine.control(Control::Seek(200)).unwrap();
    engine.control(Control::Seek(400)).unwrap();
    engine.control(Control::Stop).unwrap();
    drop(engine);
    assert!(events.next().await.is_none());
}
