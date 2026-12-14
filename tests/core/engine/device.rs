use futures::{StreamExt, stream::BoxStream};
use nightingale::core::PlaybackSource;
use nightingale::core::engine::{Control, NativePlaybackEngine, PlaybackEngine, PlaybackEvent};
use nightingale::database::Database;
use nightingale::library;
use nightingale::network::Filters;
use nightingale::storage::Storage;
use std::error::Error;
use std::time::Duration;
use tokio::time::timeout;

type Events = BoxStream<'static, PlaybackEvent>;

fn silent_wav() -> Vec<u8> {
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
    wav.resize(44 + size as usize, 0);
    wav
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

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn Error>> {
    use PlaybackEvent::{Ended, Position, Started};
    let temp = tempfile::tempdir()?;
    let storage = Storage::at(temp.path().join("store"))?;
    let file = temp.path().join("silence.wav");
    std::fs::write(&file, silent_wav())?;
    let track = library::import(&storage, &Database::open(&storage)?, file).await?;
    assert_eq!(track.duration_ms, 2_000);
    let source = PlaybackSource::Local(track.local_path.ok_or("Missing imported WAV")?);
    let client = reqwest::Client::builder()
        .https_only(true)
        .no_proxy()
        .build()?;
    let (player, events) = NativePlaybackEngine::new(storage, client, Filters::default())?;
    let mut events = events.boxed();

    player.play(source.clone(), 0, 0.0)?;
    expect(&mut events, &[Started(2_000), Position(0), Position(250)]).await?;
    player.control(Control::Pause)?;
    player.control(Control::Seek(1_000))?;
    expect(&mut events, &[Started(2_000), Position(1_000)]).await?;
    stationary(&mut events).await?;
    player.control(Control::Resume)?;
    expect(&mut events, &[Position(1_250)]).await?;
    player.control(Control::Stop)?;
    stationary(&mut events).await?;

    for next in [source.clone(), source] {
        player.play(next, 1_500, 0.0)?;
        expect(
            &mut events,
            &[Started(2_000), Position(1_500), Position(1_750), Ended],
        )
        .await?;
    }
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
