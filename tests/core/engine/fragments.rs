use super::*;
use crate::core::{FragmentSource, fmp4};
use crate::network::Filters;
use futures::future::BoxFuture;
use std::sync::Mutex;

#[derive(Default)]
struct Movie {
    requested: Mutex<Vec<usize>>,
    fail: Option<usize>,
}

impl FragmentSource for Movie {
    fn provider(&self) -> &'static str {
        "test"
    }

    fn url(&self) -> &str {
        "https://example.org/private/playlist.m3u8"
    }

    fn duration_ms(&self) -> u64 {
        92
    }

    fn fragment_count(&self) -> usize {
        5
    }

    fn fragment_at(&self, ms: u64) -> (usize, u64) {
        ((ms / 23) as usize + 1, ms / 23 * 23)
    }

    fn fragment(&self, index: usize) -> BoxFuture<'_, Result<Arc<[u8]>, String>> {
        Box::pin(async move {
            self.requested.lock().unwrap().push(index);
            if self.fail == Some(index) {
                return Err("https://example.org/private?signature=secret".into());
            }
            match index {
                0 => Ok(fmp4::initialization().into()),
                1..=4 => Ok(fmp4::fragment(index as u32).into()),
                _ => panic!("read past the end"),
            }
        })
    }

    fn buffered_fragment(&self, index: usize) -> BoxFuture<'_, Option<Arc<[u8]>>> {
        Box::pin(async move {
            if self.fail == Some(index) {
                return None;
            }
            match index {
                0 => Some(fmp4::initialization().into()),
                1..=4 => Some(fmp4::fragment(index as u32).into()),
                _ => panic!("read past the end"),
            }
        })
    }
}

fn remote() -> Remote {
    Remote::new(crate::network::client().unwrap(), Filters::default())
}

async fn samples(movie: Arc<Movie>, ms: u64) -> (usize, bool) {
    tokio::task::spawn_blocking(move || {
        let (_tx, rx) = tokio::sync::watch::channel(super::super::request::Request::default());
        let interrupt = Interrupt::new(tokio::runtime::Handle::current(), rx, 0);
        let failed = Arc::new(AtomicBool::new(false));
        let reader = decode(&remote(), interrupt, &Fragments(movie), ms, failed.clone()).unwrap();
        assert_eq!(reader.channels().get(), 2);
        assert_eq!(reader.sample_rate().get(), 44100);
        (reader.count(), failed.load(Ordering::Relaxed))
    })
    .await
    .unwrap()
}

#[tokio::test]
async fn plays_aac_without_a_total_byte_length_and_seeks_to_the_right_fragment() {
    let movie = Arc::new(Movie::default());
    assert_eq!(samples(movie.clone(), 56).await, (4096 - 882, false));
    assert_eq!(*movie.requested.lock().unwrap(), [0, 3, 4]);
    assert_eq!(samples(Arc::default(), 0).await, (8192, false));
    assert_eq!(samples(Arc::default(), 92).await, (8192, false));
}

#[tokio::test]
async fn prefetch_only_requests_initialization_and_first_fragment() {
    let movie = Arc::new(Movie::default());
    let stream = Fragments(movie.clone());
    assert!(!format!("{stream:?}").contains("private"));
    prefetch(&remote(), &stream).await.unwrap();
    assert_eq!(*movie.requested.lock().unwrap(), [0, 1]);
}

#[tokio::test]
async fn hls_preview_decodes_only_buffered_audio_without_downloading_a_missing_fragment() {
    use crate::core::engine::{PlaybackSource, Preview, request::Request};

    tokio::task::spawn_blocking(|| {
        for (fail, samples) in [(None, 8192), (Some(3), 4096)] {
            let movie = Arc::new(Movie {
                fail,
                ..Movie::default()
            });
            let source = PlaybackSource::Fragments(Fragments(movie.clone()));
            let (tx, rx) = tokio::sync::watch::channel(Request::default());
            let interrupt = Interrupt::new(tokio::runtime::Handle::current(), rx, 0);
            let preview =
                Preview::new(&source, &remote(), &Default::default(), interrupt.clone()).unwrap();
            assert_eq!(preview.decode().unwrap().count(), samples);
            assert_eq!(preview.failed(), fail.is_some());
            assert!(movie.requested.lock().unwrap().is_empty());
            tx.send_modify(|request| request.position = 46);
            assert!(Preview::new(&source, &remote(), &Default::default(), interrupt).is_none());
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn failed_fragment_is_not_a_normal_end_or_a_leaked_address() {
    let movie = Arc::new(Movie {
        fail: Some(3),
        ..Movie::default()
    });
    assert_eq!(samples(movie, 0).await, (4096, true));
    let first = Fragments(Arc::new(Movie {
        fail: Some(1),
        ..Movie::default()
    }));
    let error = prefetch(&remote(), &first).await.unwrap_err();
    assert!(!error.contains("secret"));
}
