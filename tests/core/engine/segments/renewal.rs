use super::*;
use std::sync::Mutex;

struct Recording {
    url: &'static str,
    version: &'static str,
    size: u64,
    replacement: Option<Arc<Recording>>,
    offsets: Mutex<Vec<u64>>,
}

impl Recording {
    fn new(url: &'static str, size: u64) -> Self {
        Self {
            url,
            version: "recording-a",
            size,
            replacement: None,
            offsets: Mutex::default(),
        }
    }

    fn expired(next: &Arc<Self>) -> Arc<Self> {
        Arc::new(Self {
            replacement: Some(next.clone()),
            ..Self::new(URL, next.size)
        })
    }
}

impl SegmentSource for Recording {
    fn provider(&self) -> &'static str {
        "youtube"
    }

    fn url(&self) -> &str {
        self.url
    }

    fn size(&self) -> u64 {
        self.size
    }

    fn version(&self) -> Option<&str> {
        Some(self.version)
    }

    fn refresh(&self) -> Option<BoxFuture<'_, Result<Segments, String>>> {
        let next = Segments(self.replacement.clone()?);
        Some(Box::pin(async move { Ok(next) }))
    }

    fn chunk(&self, position: u64) -> BoxFuture<'_, Result<Chunk, SegmentError>> {
        Box::pin(async move {
            self.offsets.lock().unwrap().push(position);
            if self.replacement.is_some() && position > 0 {
                return Err(SegmentError::Forbidden(None));
            }
            Ok(Chunk {
                offset: position,
                data: Arc::from([position as u8; 4]),
            })
        })
    }
}

#[tokio::test(start_paused = true)]
async fn fresh_address_continues_the_same_recording_from_the_first_missing_byte() {
    let next = Arc::new(Recording::new("https://example.org/fresh", 12));
    let old = Recording::expired(&next);
    let bank = Bank::default();
    let stream = bank.prepare(Segments(old.clone()));
    let start = tokio::time::Instant::now();
    buffer::fill(&stream).await.unwrap();
    assert_eq!(start.elapsed(), Duration::from_millis(600));
    let active = bank.activate(Segments(old.clone()));
    assert!(complete(&active));
    assert_eq!(&*active.read(0).await.unwrap().data, &[0; 4]);
    assert_eq!(&*active.read(4).await.unwrap().data, &[4; 4]);
    assert_eq!(*old.offsets.lock().unwrap(), [0, 4, 4]);
    assert_eq!(*next.offsets.lock().unwrap(), [4, 8]);
}

#[tokio::test(start_paused = true)]
async fn renewal_cannot_replace_audio_with_another_version_or_an_untrusted_url() {
    let remote = remote(Filters::default());
    let next = Arc::new(Recording {
        version: "recording-b",
        ..Recording::new("https://example.org/other", 12)
    });
    let original = Segments(Recording::expired(&next));
    let mut current = original.clone();
    transfer::renew(&remote, &mut current).await.unwrap();
    assert_eq!(current, original);

    let unsafe_url = Arc::new(Recording::new("http://localhost/audio", 12));
    let stream = Bank::new(remote).activate(Segments(Recording::expired(&unsafe_url)));
    assert!(buffer::fill(&stream).await.is_err());
    assert_eq!(stream.0.buffered_bytes(), Some(4));
    assert!(unsafe_url.offsets.lock().unwrap().is_empty());
}

#[tokio::test(start_paused = true)]
async fn oversized_tracks_reuse_the_renewed_address_without_caching_the_recording() {
    let next = Arc::new(Recording::new(
        "https://example.org/fresh",
        40 * 1024 * 1024,
    ));
    let old = Recording::expired(&next);
    let stream = Bank::default().activate(Segments(old.clone()));
    assert!(!buffer::supported(&stream));
    stream.read(4).await.unwrap();
    stream.read(8).await.unwrap();
    assert_eq!(*old.offsets.lock().unwrap(), [4, 4]);
    assert_eq!(*next.offsets.lock().unwrap(), [4, 8]);
    assert_eq!(stream.0.buffered_bytes(), Some(0));
}

#[tokio::test]
async fn large_youtube_tracks_start_the_next_request_on_the_first_read_of_a_short_chunk() {
    spawn_blocking(|| {
        let origin = Arc::new(Recording::new(URL, 40 * 1024 * 1024));
        let stream = Bank::default().activate(Segments(origin.clone()));
        let (_sender, interrupt) = interrupt();
        let remote = remote(Filters::default());
        let mut reader = Reader::open(&remote, interrupt, &stream, Arc::default()).unwrap();
        reader.prime(0).unwrap();
        let mut bytes = [0; 8];
        reader.read_exact(&mut bytes[..1]).unwrap();
        assert!(reader.pending.is_some());
        reader.read_exact(&mut bytes[1..5]).unwrap();
        assert_eq!(&bytes[..5], &[0, 0, 0, 0, 4]);
        let offsets = origin.offsets.lock().unwrap();
        assert!(offsets.starts_with(&[0, 4]));
        assert!(offsets.len() <= 3);
    })
    .await
    .unwrap();
}
