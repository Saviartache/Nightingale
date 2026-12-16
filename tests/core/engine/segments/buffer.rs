use super::*;
use crate::core::SegmentError;
use futures::{FutureExt, poll};
use std::sync::atomic::{AtomicUsize, Ordering};

fn buffered(source: Segments) -> Segments {
    super::super::Bank::default().activate(source)
}

struct Audio {
    size: u64,
    calls: AtomicUsize,
    respond: fn(u64) -> Chunk,
}

impl Audio {
    fn new(size: u64, respond: fn(u64) -> Chunk) -> Arc<Self> {
        Arc::new(Self {
            size,
            calls: AtomicUsize::new(0),
            respond,
        })
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::Relaxed)
    }
}

impl SegmentSource for Audio {
    fn provider(&self) -> &'static str {
        "test"
    }

    fn url(&self) -> &str {
        "https://example.org/song"
    }

    fn size(&self) -> u64 {
        self.size
    }

    fn duration_ms(&self) -> Option<u64> {
        Some(42_000)
    }

    fn chunk(&self, position: u64) -> BoxFuture<'_, Result<Chunk, SegmentError>> {
        Box::pin(async move {
            self.calls.fetch_add(1, Ordering::Relaxed);
            tokio::task::yield_now().await;
            Ok((self.respond)(position))
        })
    }
}

#[test]
fn wrapping_is_lazy_and_preserves_metadata_and_ineligible_sources() {
    for (size, enabled) in [
        (0, false),
        (1, true),
        (MAX_BYTES, true),
        (MAX_BYTES + 1, false),
    ] {
        let original = Segments(Audio::new(size, |_| panic!("unexpected fetch")));
        assert_eq!(eligible(&original), enabled);
        let source = buffered(original.clone());
        assert_eq!(source != original, enabled);
        assert_eq!(source.0.provider(), original.0.provider());
        assert_eq!(source.0.url(), original.0.url());
        assert_eq!(source.0.size(), size);
        assert_eq!(source.0.duration_ms(), Some(42_000));
    }
}

#[tokio::test]
async fn readers_share_inflight_chunks_and_hits_ignore_other_pending_reads() {
    let audio = Audio::new(8, |position| Chunk {
        offset: position / 4 * 4,
        data: Arc::from([1, 2, 3, 4]),
    });
    let source = buffered(Segments(audio.clone()));
    let mut first = source.0.chunk(0);
    let mut second = source.0.chunk(3);
    assert!(poll!(&mut first).is_pending());
    assert!(poll!(&mut second).is_pending());
    let chunk = first.await.unwrap();
    assert!(Arc::ptr_eq(&chunk.data, &second.await.unwrap().data));
    assert_eq!(audio.calls(), 1);

    let mut pending = source.0.chunk(4);
    assert!(poll!(&mut pending).is_pending());
    let hit = source.read(2).now_or_never().unwrap().unwrap();
    assert!(Arc::ptr_eq(&chunk.data, &hit.data));
    drop(pending);
    assert_eq!(source.read(4).await.unwrap().offset, 4);
    assert_eq!(audio.calls(), 3);
}

#[tokio::test]
async fn preloading_and_playback_share_reads_even_if_the_tail_arrives_first() {
    let audio = Audio::new(12, |position| Chunk {
        offset: position / 4 * 4,
        data: Arc::from([1, 2, 3, 4]),
    });
    let source = buffered(Segments(audio.clone()));
    source.read(9).await.unwrap();
    assert!(!complete(&source));
    let (preload, playback, preview) = tokio::join!(fill(&source), source.read(1), fill(&source));
    preload.unwrap();
    playback.unwrap();
    preview.unwrap();
    assert!(complete(&source));
    assert_eq!(audio.calls(), 3);
}

#[tokio::test]
async fn preview_waits_for_the_exact_range_without_starting_or_blocking_downloads() {
    let audio = Audio::new(12, |position| Chunk {
        offset: position / 4 * 4,
        data: Arc::from([1, 2, 3, 4]),
    });
    let source = buffered(Segments(audio.clone()));
    let mut preview = source.0.buffered_chunk(5);
    assert!(poll!(&mut preview).is_pending());
    assert_eq!(audio.calls(), 0);
    source.read(8).await.unwrap();
    assert!(poll!(&mut preview).is_pending());
    assert_eq!(audio.calls(), 1);
    let playback = source.read(4).await.unwrap();
    let cached = preview.now_or_never().unwrap().unwrap();
    assert!(Arc::ptr_eq(&cached.data, &playback.data));
    assert_eq!(audio.calls(), 2);
}

#[tokio::test]
async fn overlapping_responses_never_claim_complete_coverage() {
    let audio = Audio::new(6, |position| Chunk {
        offset: if position == 0 { 0 } else { 2 },
        data: Arc::from([1, 2, 3, 4]),
    });
    let source = buffered(Segments(audio.clone()));
    assert!(fill(&source).await.is_err());
    assert!(!complete(&source));
    assert_eq!(audio.calls(), 2);
}

#[tokio::test]
async fn malformed_chunks_are_rejected_and_overlap_does_not_consume_cache_space() {
    let audio = Audio::new(8, |position| Chunk {
        offset: match position {
            0 => 0,
            4 => 2,
            5 => 6,
            6 => 0,
            _ => u64::MAX,
        },
        data: Arc::from([1, 2, 3, 4]),
    });
    let source = buffered(Segments(audio.clone()));
    assert!(source.read(8).await.is_err());
    assert_eq!(audio.calls(), 0);
    let first = source.read(0).await.unwrap();
    let overlap = Arc::downgrade(&source.read(4).await.unwrap().data);
    assert!(overlap.upgrade().is_none());
    assert!(Arc::ptr_eq(
        &source.read(3).await.unwrap().data,
        &first.data
    ));
    for position in [5, 6, 7] {
        assert!(source.read(position).await.is_err());
    }
}

#[tokio::test]
async fn tiny_chunks_are_bounded_without_interrupting_playback() {
    let audio = Audio::new(MAX_BYTES, |offset| Chunk {
        offset,
        data: Arc::from([1]),
    });
    let source = buffered(Segments(audio.clone()));
    for offset in 0..=MAX_CHUNKS as u64 {
        assert_eq!(source.read(offset).await.unwrap().offset, offset);
    }
    source.read(0).await.unwrap();
    source.read(MAX_CHUNKS as u64).await.unwrap();
    assert_eq!(audio.calls(), MAX_CHUNKS + 2);
}

#[tokio::test]
async fn read_ahead_stops_when_the_chunk_limit_is_reached() {
    let audio = Audio::new(MAX_BYTES, |offset| Chunk {
        offset,
        data: Arc::from([1]),
    });
    let source = buffered(Segments(audio.clone()));
    assert!(fill(&source).await.is_err());
    assert!(!complete(&source));
    assert_eq!(audio.calls(), MAX_CHUNKS);
}
