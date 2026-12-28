use super::*;
use crate::core::engine::{PlaybackSource, decode::duration_ms, request::Request};
use crate::core::{SegmentError, SegmentSource};
use crate::network::{Filters, RequestFilter};
use futures::future::BoxFuture;
use std::sync::atomic::AtomicUsize;
use std::sync::mpsc;
use tokio::sync::{oneshot, watch};
use tokio::{runtime::Handle, task::spawn_blocking};

#[path = "segments/preload.rs"]
mod preload_tests;
#[path = "segments/renewal.rs"]
mod renewal_tests;
#[path = "segments/resume.rs"]
mod resume_tests;
#[path = "segments/retry.rs"]
mod retry_tests;

const URL: &str = "https://example.org/private/stream";

struct Audio {
    url: &'static str,
    size: u64,
    calls: AtomicUsize,
    respond: fn(u64) -> Result<Chunk, SegmentError>,
}

impl Audio {
    fn new() -> Self {
        Self {
            url: URL,
            size: 8,
            calls: AtomicUsize::new(0),
            respond: |position| {
                let offset = position / 4 * 4;
                let data = &b"abcdefgh"[offset as usize..][..4];
                Ok(Chunk {
                    offset,
                    data: data.into(),
                })
            },
        }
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
        self.url
    }

    fn size(&self) -> u64 {
        self.size
    }

    fn chunk(&self, position: u64) -> BoxFuture<'_, Result<Chunk, SegmentError>> {
        self.calls.fetch_add(1, Ordering::Relaxed);
        Box::pin(async move { (self.respond)(position) })
    }
}

fn remote(filters: Filters) -> Remote {
    Remote::new(crate::network::client().unwrap(), filters)
}

fn interrupt() -> (watch::Sender<Request>, Interrupt) {
    let (sender, receiver) = watch::channel(Request::default());
    (sender, Interrupt::new(Handle::current(), receiver, 0))
}

#[test]
fn identity_is_per_source_and_debug_hides_the_address() {
    let media = Segments(Arc::new(Audio::new()));
    assert_eq!(media, media.clone());
    assert_ne!(media, Segments(Arc::new(Audio::new())));
    assert!(!format!("{media:?}").contains("private"));
    let source = PlaybackSource::Segments(media);
    assert!(!format!("{source:?}").contains("private"));
}

#[tokio::test]
async fn prefetch_and_seek_request_only_the_required_chunks() {
    let audio = Arc::new(Audio::new());
    let source = Segments(audio.clone());
    let remote = remote(Filters::default());
    preload(&remote, &source).await.unwrap();
    assert_eq!(audio.calls(), 1);
    spawn_blocking(move || {
        let (_sender, interrupt) = interrupt();
        let failed = Arc::new(AtomicBool::new(false));
        let mut reader = Reader::open(&remote, interrupt, &source, failed.clone()).unwrap();
        assert_eq!(reader.byte_len(), 8);
        assert_eq!(reader.read(&mut []).unwrap(), 0);
        assert_eq!(reader.seek(SeekFrom::Start(2)).unwrap(), 2);
        assert_eq!(audio.calls(), 1);
        let mut bytes = [0; 4];
        reader.read_exact(&mut bytes).unwrap();
        assert_eq!(&bytes, b"cdef");
        assert_eq!(audio.calls(), 3);
        assert_eq!(reader.seek(SeekFrom::Current(-2)).unwrap(), 4);
        reader.read_exact(&mut bytes).unwrap();
        assert_eq!(&bytes, b"efgh");
        assert_eq!(reader.read(&mut bytes).unwrap(), 0);
        assert_eq!(reader.read(&mut bytes).unwrap(), 0);
        assert!(reader.seek(SeekFrom::End(1)).is_err());
        assert!(reader.seek(SeekFrom::Current(-9)).is_err());
        assert_eq!(reader.stream_position().unwrap(), 8);
        assert_eq!(audio.calls(), 3);
        reader.seek(SeekFrom::End(-7)).unwrap();
        reader.read_exact(&mut bytes[..2]).unwrap();
        assert_eq!(&bytes[..2], b"bc");
        assert_eq!(audio.calls(), 4);
        assert!(!failed.load(Ordering::Relaxed));
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn empty_recording_never_requests_a_chunk() {
    let remote = remote(Filters::default());
    let audio = Arc::new(Audio {
        size: 0,
        ..Audio::new()
    });
    let source = Segments(audio.clone());
    preload(&remote, &source).await.unwrap();
    spawn_blocking(move || {
        let (_sender, interrupt) = interrupt();
        let mut reader = Reader::open(&remote, interrupt, &source, Arc::default()).unwrap();
        assert_eq!(reader.read(&mut [0]).unwrap(), 0);
    })
    .await
    .unwrap();
    assert_eq!(audio.calls(), 0);
}

#[tokio::test]
async fn player_reports_a_refusal_before_decoding_and_hides_signed_addresses() {
    spawn_blocking(|| {
        let remote = remote(Filters::default());
        let source = Segments(Arc::new(Audio {
            respond: |_| Err("YouTube отклонил запрос аудио · HTTP 403".into()),
            ..Audio::new()
        }));
        let (_sender, interrupt) = interrupt();
        let mut reader = Reader::open(&remote, interrupt, &source, Arc::default()).unwrap();
        assert_eq!(
            reader.prime(0).unwrap_err(),
            "YouTube отклонил запрос аудио · HTTP 403"
        );
        reader.source = Segments(Arc::new(Audio {
            respond: |_| Err("https://example.org/secret?signature=hidden".into()),
            ..Audio::new()
        }));
        let error = reader.prime(0).unwrap_err();
        assert!(!error.contains("secret"));
        assert!(!error.contains("hidden"));
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn malformed_or_missing_chunks_fail_instead_of_ending_playback() {
    spawn_blocking(|| {
        let remote = remote(Filters::default());
        let source = Segments(Arc::new(Audio {
            respond: |position| {
                let offset = match position {
                    0 => 1,
                    1 => {
                        return Ok(Chunk {
                            offset: 1,
                            data: Arc::from([]),
                        });
                    }
                    2 => 0,
                    3 => u64::MAX,
                    4 => return Err("unavailable".into()),
                    _ => position,
                };
                Ok(Chunk {
                    offset,
                    data: Arc::from([1, 2]),
                })
            },
            ..Audio::new()
        }));
        for position in [0, 1, 2, 3, 4, 7] {
            let (_sender, interrupt) = interrupt();
            let failed = Arc::new(AtomicBool::new(false));
            let mut reader = Reader::open(&remote, interrupt, &source, failed.clone()).unwrap();
            reader.seek(SeekFrom::Start(position)).unwrap();
            assert!(reader.read(&mut [0]).is_err());
            assert!(failed.load(Ordering::Relaxed));
        }
    })
    .await
    .unwrap();
}

struct Block;

impl RequestFilter for Block {
    fn blocked(&self, provider: &str, url: &str, source: &str, kind: &str) -> bool {
        (provider, url, source, kind) == ("test", URL, URL, "media")
    }
}

#[tokio::test]
async fn playback_and_prefetch_validate_policy_before_calling_the_provider() {
    for (url, filters) in [
        ("http://localhost/clip", Filters::default()),
        (URL, Filters::default().with(Block)),
    ] {
        let audio = Arc::new(Audio {
            url,
            ..Audio::new()
        });
        let source = Segments(audio.clone());
        let remote = remote(filters);
        assert!(preload(&remote, &source).await.is_err());
        spawn_blocking(move || {
            let (_sender, interrupt) = interrupt();
            assert!(Reader::open(&remote, interrupt, &source, Arc::default()).is_err());
        })
        .await
        .unwrap();
        assert_eq!(audio.calls(), 0);
    }
}

#[tokio::test]
async fn a_superseded_request_does_not_poll_the_next_chunk() {
    spawn_blocking(|| {
        let remote = remote(Filters::default());
        let audio = Arc::new(Audio::new());
        let source = Segments(audio.clone());
        let (sender, interrupt) = interrupt();
        let mut reader = Reader::open(&remote, interrupt, &source, Arc::default()).unwrap();
        sender.send_modify(|request| request.revision += 1);
        assert!(reader.read(&mut [0]).is_err());
        assert_eq!(audio.calls(), 0);
    })
    .await
    .unwrap();
}

const RANGE: usize = 128 * 1024;
const DEADLINE: Duration = Duration::from_secs(3);
type Reply = oneshot::Sender<Result<Chunk, SegmentError>>;

struct Ranges(mpsc::Sender<(u64, Reply)>);

impl SegmentSource for Ranges {
    fn provider(&self) -> &'static str {
        "test"
    }

    fn url(&self) -> &str {
        URL
    }

    fn size(&self) -> u64 {
        RANGE as u64 * 2
    }

    fn duration_ms(&self) -> Option<u64> {
        Some(17_000)
    }

    fn chunk(&self, position: u64) -> BoxFuture<'_, Result<Chunk, SegmentError>> {
        Box::pin(async move {
            if position == 0 {
                return Ok(Chunk {
                    offset: 0,
                    data: vec![1; RANGE].into(),
                });
            }
            let (reply, result) = oneshot::channel();
            self.0.send((position, reply)).unwrap();
            result.await.unwrap()
        })
    }
}

fn ranges() -> (Reader, watch::Sender<Request>, mpsc::Receiver<(u64, Reply)>) {
    let (tx, rx) = mpsc::channel();
    let source = Segments(Arc::new(Ranges(tx)));
    let (sender, interrupt) = interrupt();
    let remote = remote(Filters::default());
    let reader = Reader::open(&remote, interrupt, &source, Arc::default()).unwrap();
    (reader, sender, rx)
}

#[test]
fn provider_duration_fills_missing_decoder_metadata() {
    let source = PlaybackSource::Segments(Segments(Arc::new(Ranges(mpsc::channel().0))));
    assert_eq!(duration_ms(&source, None), 17_000);
    assert_eq!(duration_ms(&source, Some(Duration::ZERO)), 17_000);
    assert_eq!(duration_ms(&source, Some(Duration::from_secs(18))), 18_000);
    let unknown = PlaybackSource::Segments(Segments(Arc::new(Audio::new())));
    assert_eq!(duration_ms(&unknown, None), 0);
}

#[tokio::test]
async fn one_next_range_is_requested_before_exhaustion_and_consumed_once() {
    spawn_blocking(|| {
        let (mut reader, _sender, rx) = ranges();
        let mut bytes = vec![0; RANGE / 2];
        reader.read_exact(&mut bytes).unwrap();
        let (position, reply) = rx.recv_timeout(DEADLINE).unwrap();
        assert_eq!(position, RANGE as u64);
        reader.read_exact(&mut bytes).unwrap();
        assert!(bytes.iter().all(|&b| b == 1));
        let chunk = Chunk {
            offset: position,
            data: vec![2; RANGE].into(),
        };
        assert!(reply.send(Ok(chunk)).is_ok());
        bytes.resize(RANGE, 0);
        reader.read_exact(&mut bytes).unwrap();
        assert!(bytes.iter().all(|&b| b == 2));
        assert_eq!(reader.read(&mut bytes).unwrap(), 0);
        assert!(rx.try_recv().is_err());
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn speculative_failure_surfaces_only_when_its_bytes_are_needed() {
    spawn_blocking(|| {
        let (mut reader, _sender, rx) = ranges();
        let mut bytes = vec![0; RANGE / 2];
        reader.read_exact(&mut bytes).unwrap();
        let (_, reply) = rx.recv_timeout(DEADLINE).unwrap();
        let interruption = SegmentError::Interrupted("connection lost".into());
        assert!(reply.send(Err(interruption)).is_ok());
        reader.read_exact(&mut bytes).unwrap();
        assert!(!reader.failed.load(Ordering::Relaxed));
        assert!(reader.interrupt.segment_error.get().is_none());
        let error = reader.read(&mut bytes).unwrap_err();
        assert_eq!(error.to_string(), "connection lost");
        assert!(reader.failed.load(Ordering::Relaxed));
        assert!(matches!(
            reader.interrupt.segment_error.get(),
            Some(SegmentError::Interrupted(message)) if message == "connection lost"
        ));
        assert!(rx.try_recv().is_err());
    })
    .await
    .unwrap();
}

fn expect_cancelled(mut reply: Reply) {
    Handle::current().block_on(async {
        tokio::time::timeout(DEADLINE, reply.closed())
            .await
            .unwrap();
    });
}

#[tokio::test]
async fn seeking_and_dropping_cancel_pending_ranges() {
    spawn_blocking(|| {
        let (mut reader, _sender, rx) = ranges();
        let mut bytes = vec![0; RANGE / 2];
        reader.read_exact(&mut bytes).unwrap();
        let (_, first) = rx.recv_timeout(DEADLINE).unwrap();
        reader.rewind().unwrap();
        expect_cancelled(first);
        reader.read_exact(&mut bytes).unwrap();
        let (_, second) = rx.recv_timeout(DEADLINE).unwrap();
        drop(reader);
        expect_cancelled(second);
    })
    .await
    .unwrap();
}
