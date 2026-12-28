use super::*;
use crate::network::Filters;
use futures::{StreamExt, pin_mut};
use std::time::Duration;

#[tokio::test]
async fn equalizer_validates_both_gain_limits_without_restarting_playback() {
    use crate::core::equalizer::Curve;

    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let (engine, _events) = NativePlaybackEngine::new(NoFiles, client, Filters::default()).unwrap();
    engine
        .play(PlaybackSource::Local("song".into()), 0, 0.8)
        .unwrap();
    let revision = engine.revision();
    let mut curve = Curve {
        preamp: Some(-12),
        gains: [12; 10],
    };
    engine.control(Control::Equalizer(curve)).unwrap();
    curve.gains[9] = -13;
    assert!(engine.control(Control::Equalizer(curve)).is_err());
    curve.gains[9] = 0;
    curve.preamp = Some(13);
    assert!(engine.control(Control::Equalizer(curve)).is_err());
    assert_eq!(engine.revision(), revision);
}

#[tokio::test]
async fn invalid_input_fails_without_audio_hardware_and_worker_recovers() {
    #[cfg(feature = "catalog")]
    let temp = tempfile::tempdir().unwrap();
    #[cfg(feature = "catalog")]
    let storage = crate::storage::Storage::at(temp.path().to_owned()).unwrap();
    #[cfg(not(feature = "catalog"))]
    let storage = NoFiles;
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let (engine, events) = NativePlaybackEngine::new(storage, client, Filters::default()).unwrap();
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

struct NoFiles;

impl LocalMedia for NoFiles {
    fn open_audio(&self, _: &str) -> Result<std::fs::File, String> {
        Err("No files".into())
    }
}

#[tokio::test]
async fn prefetch_validates_before_connecting_and_does_not_change_revision() {
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let (engine, events) =
        NativePlaybackEngine::new_tagged(NoFiles, client, Filters::default()).unwrap();
    pin_mut!(events);
    let invalid = PlaybackSource::Direct("test", "http://localhost/clip".into());
    assert!(engine.prefetch(invalid.clone()).await.is_err());
    assert_eq!(engine.revision(), 0);
    engine.play(invalid, 0, 0.1).unwrap();
    let event = tokio::time::timeout(Duration::from_secs(3), events.next())
        .await
        .unwrap();
    assert!(matches!(event, Some((1, PlaybackEvent::Failed(_)))));
    assert_eq!(engine.revision(), 1);
}

#[tokio::test]
async fn only_immediate_play_can_reuse_the_device() {
    use tokio::sync::watch;

    let (commands, mut requests) = watch::channel(request::Request::default());
    commands.send_modify(|req| {
        req.revision = 1;
        req.source = Some(PlaybackSource::Local("song".into()).into());
    });
    assert!(worker::successor(&mut requests, 0).await);
    commands.send_modify(|req| {
        req.revision = 2;
        req.source = None;
    });
    assert!(!worker::successor(&mut requests, 1).await);
    assert!(!worker::successor(&mut requests, 2).await);
}
