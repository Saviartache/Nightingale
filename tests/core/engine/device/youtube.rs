use super::*;
use std::sync::atomic::AtomicUsize;
use tokio::sync::Notify;

struct Recording {
    audio: SegmentedWav,
    started: Notify,
    prefix: AtomicUsize,
    middle: AtomicUsize,
}

impl SegmentSource for Recording {
    fn provider(&self) -> &'static str {
        "youtube"
    }

    fn url(&self) -> &str {
        self.audio.url()
    }

    fn size(&self) -> u64 {
        self.audio.size()
    }

    fn chunk(&self, position: u64) -> BoxFuture<'_, Result<Chunk, SegmentError>> {
        Box::pin(async move {
            if position == 0 && self.prefix.fetch_add(1, Ordering::Relaxed) == 0 {
                return Err(SegmentError::Forbidden(None));
            }
            // Hold the 1.28 s range until playback starts, then deny it twice.
            if position == 30 * CHUNK_BYTES as u64 {
                let attempt = self.middle.fetch_add(1, Ordering::Relaxed);
                if attempt == 0 {
                    self.started.notified().await;
                }
                if attempt < 2 {
                    return Err(SegmentError::Forbidden(None));
                }
            }
            self.audio.chunk(position).await
        })
    }
}

pub(super) async fn retry(
    player: &NativePlaybackEngine,
    events: &mut Events,
    wav: &[u8],
) -> Result<(), Box<dyn Error>> {
    use PlaybackEvent::{Ended, Position, Started};
    let recording = Arc::new(Recording {
        audio: SegmentedWav::new(wav),
        started: Notify::new(),
        prefix: AtomicUsize::default(),
        middle: AtomicUsize::default(),
    });
    let source = PlaybackSource::Segments(Segments(recording.clone()));
    player.play(source, 0, 0.0)?;
    let revision = player.revision();
    expect(events, &[Started(2_000)]).await?;
    recording.started.notify_one();
    for position in (0..2_000).step_by(250) {
        expect(events, &[Position(position)]).await?;
    }
    expect(events, &[Ended]).await?;
    assert_eq!(player.revision(), revision);
    assert_eq!(recording.prefix.load(Ordering::Relaxed), 2);
    assert_eq!(recording.middle.load(Ordering::Relaxed), 3);
    assert!(player.current_cached());
    let peaks = player.signal().peaks();
    assert_eq!(peaks[0], 0.5);
    assert_eq!(peaks[360], 1.0);
    assert_eq!(peaks[450], 0.0);
    println!("YouTube 403 before startup and mid-track recovered without a playback gap");
    Ok(())
}
