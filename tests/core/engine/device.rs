#[path = "device/youtube.rs"]
mod youtube;

use futures::{StreamExt, future::BoxFuture, stream::BoxStream};
use nightingale::core::engine::{Control, NativePlaybackEngine, PlaybackEngine, PlaybackEvent};
use nightingale::core::equalizer::{Equalizer, Preset};
use nightingale::core::{
    Chunk, Packets, PcmSource, PcmStream, PlaybackSource, SegmentError, SegmentSource, Segments,
};
use nightingale::database::Database;
use nightingale::library;
use nightingale::network::Filters;
use nightingale::storage::Storage;
use std::error::Error;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::time::timeout;

type Events = BoxStream<'static, PlaybackEvent>;

fn test_wav() -> Vec<u8> {
    let sample_rate = 48_000u32;
    let bytes_per_second = sample_rate * 2;
    let size = 2 * bytes_per_second;
    let mut wav = b"RIFF".to_vec();
    wav.extend((36 + size).to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    wav.extend(sample_rate.to_le_bytes());
    wav.extend(bytes_per_second.to_le_bytes());
    wav.extend(b"\x02\0\x10\0data");
    wav.extend(size.to_le_bytes());
    // The device is muted. Verify source samples before volume, EQ and resampling.
    for level in [2048_i16, 0, 8192, 0] {
        for _ in 0..sample_rate / 4 {
            wav.extend(level.to_le_bytes());
            wav.extend((-level).to_le_bytes());
        }
    }
    wav
}

// Odd boundaries split some PCM samples across chunks.
const CHUNK_BYTES: usize = 4093;

struct SegmentedWav {
    size: u64,
    chunks: Vec<Chunk>,
    offline: AtomicBool,
    stall: Option<tokio::sync::Notify>,
}

impl SegmentedWav {
    fn new(wav: &[u8]) -> Self {
        let chunks = wav
            .chunks(CHUNK_BYTES)
            .enumerate()
            .map(|(index, bytes)| Chunk {
                offset: (index * CHUNK_BYTES) as u64,
                data: bytes.into(),
            })
            .collect();
        Self {
            size: wav.len() as u64,
            chunks,
            offline: AtomicBool::new(false),
            stall: None,
        }
    }
}

impl SegmentSource for SegmentedWav {
    fn provider(&self) -> &'static str {
        "memory"
    }

    fn url(&self) -> &str {
        "https://media.example.org/silence.wav"
    }

    fn size(&self) -> u64 {
        self.size
    }

    fn chunk(&self, position: u64) -> BoxFuture<'_, Result<Chunk, SegmentError>> {
        Box::pin(async move {
            if self.offline.load(Ordering::Relaxed) {
                return Err("Offline".into());
            }
            assert!(position < self.size);
            if let Some(gate) = &self.stall {
                if position >= 38 * CHUNK_BYTES as u64 {
                    return Err(SegmentError::Interrupted("Lost connection".into()));
                }
                if position == 25 * CHUNK_BYTES as u64 {
                    gate.notified().await;
                }
            }
            Ok(self.chunks[position as usize / CHUNK_BYTES].clone())
        })
    }
}

async fn interruption(
    player: &NativePlaybackEngine,
    events: &mut Events,
    wav: &[u8],
) -> Result<(), Box<dyn Error>> {
    let recording = Arc::new(SegmentedWav {
        stall: Some(tokio::sync::Notify::new()),
        ..SegmentedWav::new(wav)
    });
    let source = PlaybackSource::Segments(Segments(recording.clone()));
    player.play(source, 0, 0.0)?;
    expect(events, &[PlaybackEvent::Started(2_000)]).await?;
    let mut position = 0;
    let mut transitions = Vec::new();
    loop {
        match timeout(Duration::from_secs(8), events.next()).await? {
            Some(PlaybackEvent::Position(ms)) => position = ms,
            Some(PlaybackEvent::Buffering(waiting)) => {
                transitions.push(waiting);
                if waiting {
                    recording.stall.as_ref().unwrap().notify_one();
                }
            }
            Some(PlaybackEvent::Interrupted) => break,
            event => return Err(format!("Expected stream interruption, got {event:?}").into()),
        }
    }
    assert_eq!(transitions, [true, false]);
    assert!((1_500..=1_625).contains(&position));
    println!("Buffer underrun, recovery and interrupted playback at {position} ms verified");
    Ok(())
}

struct Stereo;

impl PcmSource for Stereo {
    fn provider(&self) -> &'static str {
        "memory"
    }

    fn duration_ms(&self) -> u64 {
        2000
    }

    fn start(&self, ms: u64) -> Result<Packets, String> {
        let (tx, rx) = tokio::sync::mpsc::channel(2);
        tokio::spawn(async move {
            let remaining = (2_000 - ms) * 44_100 / 1000;
            for frame in (0..remaining).step_by(4096) {
                let count = (remaining - frame).min(4096) as usize;
                let samples = [0.125, -0.125].repeat(count);
                if tx.send(Ok(samples)).await.is_err() {
                    return;
                }
            }
        });
        Ok(rx)
    }
}

async fn expect(events: &mut Events, expected: &[PlaybackEvent]) -> Result<(), Box<dyn Error>> {
    for event in expected {
        let next = timeout(Duration::from_secs(8), events.next()).await?;
        if next.as_ref() != Some(event) {
            return Err(format!("Expected {event:?}, got {next:?}").into());
        }
        println!("{event:?}");
    }
    Ok(())
}

async fn stationary(events: &mut Events) -> Result<(), Box<dyn Error>> {
    if let Ok(event) = timeout(Duration::from_millis(650), events.next()).await {
        return Err(format!("Unexpected playback event while idle: {event:?}").into());
    }
    Ok(())
}

async fn pause_and_seek(
    player: &NativePlaybackEngine,
    events: &mut Events,
    source: PlaybackSource,
) -> Result<(), Box<dyn Error>> {
    use PlaybackEvent::{Position, Started};
    let sample_rate = if matches!(source, PlaybackSource::Pcm(_)) {
        44_100
    } else {
        48_000
    };
    player.play(source, 0, 0.0)?;
    expect(events, &[Started(2_000), Position(0), Position(250)]).await?;
    let signal = player.signal();
    assert_eq!(signal.peaks()[0], 1.0);
    assert_eq!(player.sample_rate(), Some(sample_rate));
    let revision = player.revision();
    let mut eq = Equalizer::default();
    eq.select(Preset::Rock);
    player.control(Control::Equalizer(eq.output()))?;
    assert_eq!(player.revision(), revision);
    player.control(Control::Pause)?;
    player.control(Control::Speed(150))?;
    assert_eq!(player.revision(), revision);
    player.control(Control::Seek(1_000))?;
    assert!(Arc::ptr_eq(&signal, &player.signal()));
    expect(events, &[Started(2_000), Position(1_000)]).await?;
    stationary(events).await?;
    eq.enabled = false;
    player.control(Control::Equalizer(eq.output()))?;
    player.control(Control::Resume)?;
    expect(events, &[Position(1_250)]).await
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn Error>> {
    use PlaybackEvent::{Ended, Position, Started};
    let temp = tempfile::tempdir()?;
    let storage = Storage::at(temp.path().join("store"))?;
    let file = temp.path().join("silence.wav");
    let wav = test_wav();
    std::fs::write(&file, &wav)?;
    let track = library::import(&storage, &Database::open(&storage)?, file).await?;
    assert_eq!(track.duration_ms, 2_000);
    let source = PlaybackSource::Local(track.local_path.ok_or("Missing imported WAV")?);
    let client = reqwest::Client::builder()
        .https_only(true)
        .no_proxy()
        .build()?;
    let (player, events) = NativePlaybackEngine::new(storage, client, Filters::default())?;
    let mut events = events.boxed();

    pause_and_seek(&player, &mut events, source.clone()).await?;
    player.control(Control::Stop)?;
    stationary(&mut events).await?;

    for (next, speed) in [(source.clone(), 50), (source, 200)] {
        player.control(Control::Speed(speed))?;
        player.play(next, 1_500, 0.0)?;
        expect(
            &mut events,
            &[Started(2_000), Position(1_500), Position(1_750), Ended],
        )
        .await?;
    }

    player.control(Control::Speed(100))?;
    youtube::retry(&player, &mut events, &wav).await?;
    interruption(&player, &mut events, &wav).await?;
    let recording = Arc::new(SegmentedWav::new(&wav));
    let segmented = PlaybackSource::Segments(Segments(recording.clone()));
    player.prefetch(segmented.clone()).await?;
    recording.offline.store(true, Ordering::Relaxed);
    pause_and_seek(&player, &mut events, segmented).await?;
    assert!(player.current_cached());
    let preview = player.preview().ok_or("Missing buffered preview")?;
    tokio::task::spawn_blocking(move || {
        let samples: Vec<_> = preview.decode().unwrap().collect();
        assert!(!preview.failed());
        assert_eq!(samples.len(), 96_000);
        assert_eq!(samples[0], 0.0625);
        assert_eq!(samples[24_000], 0.0);
        assert_eq!(samples[48_000], 0.25);
        assert_eq!(samples[72_000], 0.0);
    })
    .await?;
    expect(&mut events, &[Position(1_500), Position(1_750), Ended]).await?;
    let peaks = player.signal().peaks();
    assert_eq!(peaks[0], 0.5);
    assert_eq!(peaks[128], 0.0);
    assert_eq!(peaks[256], 1.0);
    assert_eq!(peaks[384], 0.0);
    println!("Offline WAV playback, buffered preview and live waveform verified");

    player.control(Control::Speed(100))?;
    let pcm = PlaybackSource::Pcm(PcmStream(Arc::new(Stereo)));
    pause_and_seek(&player, &mut events, pcm).await?;
    assert!(!player.current_cached());
    assert!(player.preview().is_none());
    expect(&mut events, &[Position(1_500), Position(1_750), Ended]).await?;
    println!("Native stereo PCM playback, pause and seek verified");

    drop(player);
    assert!(
        timeout(Duration::from_secs(2), events.next())
            .await?
            .is_none()
    );
    temp.close()?;
    println!("Silent playback, pause, seek, resume, stop and consecutive tracks verified");
    Ok(())
}
