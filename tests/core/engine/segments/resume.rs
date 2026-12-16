use super::*;
use crate::core::fmp4;
use rodio::{Decoder, Source};
use std::sync::Mutex;

struct Movie {
    init: Arc<[u8]>,
    requested: Mutex<Vec<u64>>,
}

fn indexed() -> Movie {
    let mut init = fmp4::initialization();
    let len = fmp4::fragment(1).len() as u32;
    init.extend(80u32.to_be_bytes());
    init.extend(b"sidx");
    for word in [0u32, 1, 44100, 0, 0, 4] {
        init.extend(word.to_be_bytes());
    }
    for _ in 0..4 {
        for word in [len, 1024, 0x9000_0000] {
            init.extend(word.to_be_bytes());
        }
    }
    Movie {
        init: init.into(),
        requested: Mutex::default(),
    }
}

impl SegmentSource for Movie {
    fn provider(&self) -> &'static str {
        "test"
    }

    fn url(&self) -> &str {
        URL
    }

    fn size(&self) -> u64 {
        self.init.len() as u64 + 4 * fmp4::fragment(1).len() as u64
    }

    fn duration_ms(&self) -> Option<u64> {
        Some(93)
    }

    fn chunk(&self, position: u64) -> BoxFuture<'_, Result<Chunk, SegmentError>> {
        Box::pin(async move {
            self.requested.lock().unwrap().push(position);
            let data = if position == 0 {
                self.init.clone()
            } else {
                let offset = position - self.init.len() as u64;
                let len = fmp4::fragment(1).len() as u64;
                assert!(offset.is_multiple_of(len));
                fmp4::fragment((offset / len + 1) as u32).into()
            };
            Ok(Chunk {
                offset: position,
                data,
            })
        })
    }
}

#[tokio::test]
async fn resume_decodes_from_indexed_fragment_without_reading_earlier_audio() {
    spawn_blocking(|| {
        let movie = Arc::new(indexed());
        let source = Segments(movie.clone());
        let (_sender, interrupt) = interrupt();
        let remote = remote(Filters::default());
        let mut reader = Reader::open(&remote, interrupt, &source, Arc::default()).unwrap();
        let origin = reader.prime(56).unwrap();
        assert_eq!(origin, Duration::from_nanos(46_439_910));
        let len = reader.byte_len();
        let mut decoder = Decoder::builder()
            .with_data(reader)
            .with_byte_len(len)
            .with_seekable(false)
            .build()
            .unwrap();
        decoder
            .try_seek(Duration::from_millis(56) - origin)
            .unwrap();
        let expected_frames = 4 * 1024 - 56 * 44_100 / 1000;
        assert!((decoder.count() / 2).abs_diff(expected_frames) <= 1);
        let size = fmp4::fragment(1).len() as u64;
        let target = movie.init.len() as u64 + 2 * size;
        assert_eq!(*movie.requested.lock().unwrap(), [0, target, target + size]);
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn background_buffer_prioritizes_the_resume_point_then_completes_the_recording() {
    let movie = Arc::new(indexed());
    let source = Bank::default().activate(Segments(movie.clone()));
    let first = movie.init.len() as u64;
    let size = fmp4::fragment(1).len() as u64;
    let tail = first + size * 2;
    buffer::fill_from(&source, tail).await.unwrap();
    assert!(complete(&source));
    assert_eq!(
        *movie.requested.lock().unwrap(),
        [tail, tail + size, 0, first, first + size]
    );
}

#[test]
fn incomplete_and_inconsistent_indexes_fall_back_to_normal_decoding() {
    let movie = indexed();
    let size = movie.size();
    let init = movie.init.as_ref();
    let base = fmp4::initialization().len();
    assert!(index::target(init, size, 1).is_none());
    assert!(index::target(init, size, 93).is_none());
    assert!(index::target(init, size, u64::MAX).is_none());
    assert!(index::target(init, size + 1, 56).is_none());
    for len in 0..init.len() {
        assert!(index::target(&init[..len], size, 56).is_none());
    }
    for (offset, value) in [
        (0, u32::MAX),
        (8, 2 << 24),
        (16, 0),
        (20, 1),
        (24, 1),
        (28, 5),
        (32, 1 << 31),
        (36, 0),
        (64, 0),
        (68, 0),
    ] {
        let mut bad = init.to_vec();
        bad[base + offset..base + offset + 4].copy_from_slice(&value.to_be_bytes());
        assert!(index::target(&bad, size, 56).is_none(), "{offset}");
    }
}

#[test]
fn rounding_the_final_fragment_start_does_not_skip_the_last_frame() {
    let movie = indexed();
    let mut init = movie.init.to_vec();
    let base = fmp4::initialization().len();
    init.extend_from_within(init.len() - 12..);
    init[base..base + 4].copy_from_slice(&92u32.to_be_bytes());
    init[base + 28..base + 32].copy_from_slice(&5u32.to_be_bytes());
    let size = init.len() + 5 * fmp4::fragment(1).len();
    let target = index::target(&init, size as u64, 116).unwrap();
    let remaining = Duration::from_millis(116) - target.origin;
    assert!(remaining.as_nanos() * 44_100 < 1024 * 1_000_000_000);
}

#[test]
fn wide_index_and_only_self_contained_fragments_support_resume() {
    let movie = indexed();
    let mut init = movie.init.to_vec();
    let base = fmp4::initialization().len();
    init.splice(base + 20..base + 20, [0; 8]);
    init[base..base + 4].copy_from_slice(&88u32.to_be_bytes());
    init[base + 8] = 1;
    let target = index::target(&init, movie.size() + 8, 56).unwrap();
    let mut fragment = fmp4::fragment(3);
    assert_eq!(target.offset, (init.len() + 2 * fragment.len()) as u64);
    assert_eq!(target.origin, Duration::from_nanos(46_439_910));
    assert!(index::relocatable(&fragment));
    assert!(!index::relocatable(&fragment[..16]));
    let tfhd = fragment.windows(4).position(|s| s == b"tfhd").unwrap();
    fragment[tfhd + 7] |= 1;
    assert!(!index::relocatable(&fragment));
}
