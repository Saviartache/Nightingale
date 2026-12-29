use super::*;
use librespot_core::SessionConfig;
use std::time::Duration;

const URI: &str = "spotify:track:1301WleyT98MSxVHPZCA6M";

fn track() -> SpotifyUri {
    SpotifyUri::from_uri(URI).unwrap()
}

fn open(session: &Session, uri: &str) -> Result<PlaybackSource, String> {
    source(session.clone(), Arc::default(), uri, 42_000)
}

#[tokio::test]
async fn accepts_only_canonical_tracks_and_rechecks_access_before_playing() {
    let session = Session::new(SessionConfig::default(), None);
    assert!(open(&session, URI).is_err());
    session.set_user_attribute("type", "premium");
    for bad in [
        "spotify:track:short",
        "track:1301WleyT98MSxVHPZCA6M",
        "spotify:track:1301WleyT98MSxVHPZCA6M:more",
        "spotify:track:ZZZZZZZZZZZZZZZZZZZZZZ",
        "spotify:album:1301WleyT98MSxVHPZCA6M",
        "spotify:episode:1301WleyT98MSxVHPZCA6M",
        "spotify:local:artist:album:title:90",
    ] {
        assert!(open(&session, bad).is_err(), "{bad}");
    }
    let playback = open(&session, URI).unwrap();
    assert!(!format!("{playback:?}").contains(URI));
    let PlaybackSource::Pcm(stream) = playback else {
        panic!("expected native PCM");
    };
    assert_eq!(stream.0.provider(), "spotify");
    assert_eq!(stream.0.duration_ms(), 42_000);
    assert!(stream.0.start(u64::MAX).is_err());
    session.shutdown();
    assert!(stream.0.start(0).is_err());
    assert!(open(&session, URI).is_err());
}

#[tokio::test]
async fn superseded_and_signed_out_seeks_never_launch_a_decoder() {
    let session = Session::new(SessionConfig::default(), None);
    session.set_user_attribute("type", "premium");
    let stream = Stream {
        session,
        access: Arc::default(),
        track: links::track_id(URI).unwrap(),
        duration_ms: 20_000,
        lane: Arc::default(),
    };
    let active = stream.lane.lock().await;
    let (tx, rx) = mpsc::channel(1);
    let pending = tokio::spawn(stream.clone().play(tx, 8000));
    drop(rx);
    tokio::time::timeout(Duration::from_secs(2), pending)
        .await
        .unwrap()
        .unwrap();
    let mut next = stream.start(9000).unwrap();
    stream.session.shutdown();
    drop(active);
    assert_eq!(next.recv().await, Some(Err(LOGIN.into())));
    assert!(next.recv().await.is_none());
}

#[tokio::test]
async fn final_pcm_survives_end_of_track_and_player_cleanup() {
    let (tx, mut rx) = mpsc::channel(2);
    let (events, incoming) = mpsc::unbounded_channel();
    let mut sink = Audio::new(&tx);
    let mut samples = vec![0.25; 16_384];
    samples.extend([0.75, -0.5]);
    sink.write(AudioPacket::Samples(samples), &mut Converter::new(None))
        .unwrap();
    for event in [
        PlayerEvent::Unavailable {
            play_request_id: 16,
            track_id: track(),
        },
        PlayerEvent::EndOfTrack {
            play_request_id: 17,
            track_id: track(),
        },
    ] {
        events.send(event).unwrap();
    }
    let end = monitor(&tx, incoming, 17, &sink.samples, 186).await;
    assert_eq!(end, End::Complete);
    drop(tx);
    assert_eq!(rx.recv().await.unwrap().unwrap(), vec![0.25; 16_384]);
    assert_eq!(rx.recv().await.unwrap().unwrap(), [0.75, -0.5]);
    assert!(rx.recv().await.is_none());
}

#[tokio::test]
async fn rejects_raw_invalid_or_non_stereo_audio() {
    let (tx, mut rx) = mpsc::channel(1);
    let mut sink = Audio::new(&tx);
    for invalid in [
        AudioPacket::Raw(vec![1, 2]),
        AudioPacket::Samples(vec![0.5]),
        AudioPacket::Samples(vec![f64::NAN, 1.0]),
        AudioPacket::Samples(vec![0.0, f64::MAX]),
    ] {
        assert!(sink.write(invalid, &mut Converter::new(None)).is_err());
    }
    assert!(rx.try_recv().is_err());
}

#[tokio::test]
async fn failures_before_and_after_the_first_sample_are_told_apart() {
    for event in [
        Some(PlayerEvent::Unavailable {
            play_request_id: 1,
            track_id: track(),
        }),
        Some(PlayerEvent::EndOfTrack {
            play_request_id: 1,
            track_id: track(),
        }),
        None,
    ] {
        for (samples, expected) in [(0, End::Silent), (1024, End::Broken)] {
            let (tx, _rx) = mpsc::channel(1);
            let (events, incoming) = mpsc::unbounded_channel();
            if let Some(event) = event.clone() {
                events.send(event).unwrap();
            }
            drop(events);
            let samples = AtomicU64::new(samples);
            assert_eq!(monitor(&tx, incoming, 1, &samples, 30_000).await, expected);
        }
    }
}

#[tokio::test]
async fn long_decoder_poll_keeps_progress_under_backpressure() {
    let (tx, mut rx) = mpsc::channel(2);
    let writer = std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let mut sink = Audio::new(&tx);
        let mut converter = Converter::new(None);
        runtime.block_on(async {
            for _ in 0..512 {
                let packet = AudioPacket::Samples(vec![0.25, -0.5]);
                sink.write(packet, &mut converter).unwrap();
            }
        });
    });
    tokio::time::timeout(Duration::from_secs(3), async {
        for _ in 0..512 {
            assert_eq!(rx.recv().await.unwrap().unwrap(), [0.25, -0.5]);
        }
        assert!(rx.recv().await.is_none());
    })
    .await
    .unwrap();
    writer.join().unwrap();
}

#[tokio::test]
async fn dropping_a_full_receiver_cancels_both_writer_and_monitor() {
    let (tx, mut rx) = mpsc::channel(1);
    let (_events, incoming) = mpsc::unbounded_channel();
    let mut sink = Audio::new(&tx);
    let samples = sink.samples.clone();
    let events = tokio::spawn(async move { monitor(&tx, incoming, 1, &samples, 0).await });
    let writer = tokio::task::spawn_blocking(move || {
        let packet = AudioPacket::Samples(vec![0.25; 3 * 16_384]);
        sink.write(packet, &mut Converter::new(None))
    });
    tokio::time::timeout(Duration::from_secs(2), async {
        assert!(rx.recv().await.unwrap().is_ok());
        drop(rx);
        assert_eq!(events.await.unwrap(), End::Complete);
        assert!(writer.await.unwrap().is_err());
    })
    .await
    .unwrap();
}
