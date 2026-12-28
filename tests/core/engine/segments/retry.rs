use super::*;
use futures::{FutureExt, poll};
use tokio::time::{Instant, advance};

struct Refusals {
    count: AtomicUsize,
    provider: &'static str,
    until: usize,
}

impl Refusals {
    fn youtube(until: usize) -> Arc<Self> {
        Arc::new(Self {
            count: AtomicUsize::default(),
            provider: "youtube",
            until,
        })
    }

    fn attempts(&self) -> usize {
        self.count.load(Ordering::Relaxed)
    }
}

impl SegmentSource for Refusals {
    fn provider(&self) -> &'static str {
        self.provider
    }

    fn url(&self) -> &str {
        URL
    }

    fn size(&self) -> u64 {
        8
    }

    fn chunk(&self, position: u64) -> BoxFuture<'_, Result<Chunk, SegmentError>> {
        Box::pin(async move {
            if position == 0 {
                return Ok(Chunk {
                    offset: 0,
                    data: Arc::from(*b"abcd"),
                });
            }
            assert_eq!(position, 4);
            if self.count.fetch_add(1, Ordering::Relaxed) < self.until {
                return Err(SegmentError::Forbidden(Some(Duration::from_secs(8))));
            }
            Ok(Chunk {
                offset: position,
                data: Arc::from(*b"efgh"),
            })
        })
    }
}

#[tokio::test(start_paused = true)]
async fn preload_and_decoder_share_retries_beyond_the_read_timeout() {
    let refusals = Refusals::youtube(5);
    let stream = Bank::default().activate(Segments(refusals.clone()));
    let mut load = Box::pin(buffer::fill(&stream));
    assert!(poll!(&mut load).is_pending());
    assert_eq!(refusals.attempts(), 1);
    assert!(!complete(&stream));
    let prefix = fetch(&stream, 8, 0, READ_TIMEOUT).now_or_never().unwrap();
    assert_eq!(&*prefix.unwrap().0.data, b"abcd");
    let start = Instant::now();
    let (loaded, tail) = tokio::join!(load, fetch(&stream, 8, 4, READ_TIMEOUT));
    loaded.unwrap();
    assert!(start.elapsed() >= Duration::from_secs(40));
    assert_eq!(refusals.attempts(), 6);
    assert_eq!(&*tail.unwrap().0.data, b"efgh");
    assert!(complete(&stream));
}

#[tokio::test(start_paused = true)]
async fn cancelling_retries_leaves_the_prefix_available_without_background_requests() {
    let refusals = Refusals::youtube(usize::MAX);
    let stream = Bank::default().prepare(Segments(refusals.clone()));
    let mut load = Box::pin(buffer::fill(&stream));
    assert!(poll!(&mut load).is_pending());
    advance(Duration::from_secs(7)).await;
    assert!(poll!(&mut load).is_pending());
    assert_eq!(refusals.attempts(), 1);
    drop(load);
    advance(Duration::from_secs(120)).await;
    assert_eq!(refusals.attempts(), 1);
    assert_eq!(stream.0.buffered_bytes(), Some(4));
}

#[tokio::test(start_paused = true)]
async fn persistent_refusals_reach_the_player() {
    let refusals = Refusals::youtube(usize::MAX);
    let stream = Bank::default().activate(Segments(refusals.clone()));
    assert!(matches!(
        fetch(&stream, 8, 4, READ_TIMEOUT).await,
        Err(SegmentError::Forbidden(_))
    ));
    assert_eq!(refusals.attempts(), 6);
}

#[tokio::test(start_paused = true)]
async fn single_range_retries_but_other_providers_stop_on_forbidden() {
    let refusals = Refusals::youtube(5);
    let stream = Bank::default().activate(Segments(refusals.clone()));
    let (chunk, _) = fetch(&stream, 8, 4, READ_TIMEOUT).await.unwrap();
    assert_eq!(&*chunk.data, b"efgh");
    assert_eq!(refusals.attempts(), 6);

    let refusals = Arc::new(Refusals {
        provider: "test",
        count: AtomicUsize::default(),
        until: 1,
    });
    let stream = Segments(refusals.clone());
    assert!(matches!(
        fetch(&stream, 8, 4, READ_TIMEOUT).await,
        Err(SegmentError::Forbidden(_))
    ));
    assert_eq!(refusals.attempts(), 1);
}
