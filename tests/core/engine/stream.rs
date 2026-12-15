use super::*;
use crate::core::PcmSource;
use std::sync::atomic::AtomicU64;
use tokio::sync::watch;

struct TestStream(AtomicU64);

impl PcmSource for TestStream {
    fn provider(&self) -> &'static str {
        "test"
    }

    fn duration_ms(&self) -> u64 {
        12_000
    }

    fn start(&self, ms: u64) -> Result<Packets, String> {
        self.0.store(ms, Ordering::Relaxed);
        let (tx, rx) = mpsc::channel(2);
        tx.try_send(Ok(vec![0.1, 0.2])).unwrap();
        tx.try_send(Ok(vec![0.3, 0.4])).unwrap();
        Ok(rx)
    }
}

#[tokio::test]
async fn pcm_seeks_once_and_keeps_stereo_order_to_the_last_frame() {
    let stream = Arc::new(TestStream(AtomicU64::default()));
    let source = PcmStream(stream.clone());
    tokio::task::spawn_blocking(move || {
        let (_tx, rx) = watch::channel(Default::default());
        let interrupt = Interrupt::new(tokio::runtime::Handle::current(), rx, 0);
        let failed = Arc::new(AtomicBool::new(false));
        let audio = Audio::open(&source, 4000, interrupt, failed.clone()).unwrap();
        assert_eq!(stream.0.load(Ordering::Relaxed), 4000);
        assert_eq!(audio.sample_rate().get(), 44_100);
        assert_eq!(audio.channels().get(), 2);
        assert_eq!(audio.collect::<Vec<_>>(), [0.1, 0.2, 0.3, 0.4]);
        assert!(!failed.load(Ordering::Relaxed));
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn malformed_packets_and_interrupted_reads_are_not_graceful_eof() {
    tokio::task::spawn_blocking(|| {
        let (tx, rx) = watch::channel(Default::default());
        let mut interrupt = Interrupt::new(tokio::runtime::Handle::current(), rx, 0);
        let (input, mut data) = mpsc::channel(1);
        for packet in [vec![], vec![0.0], vec![f32::NAN, 1.0], vec![0.1; 16_386]] {
            input.try_send(Ok(packet)).unwrap();
            assert!(next_packet(&mut data, &mut interrupt).is_err());
        }
        tx.send_modify(|req| req.revision += 1);
        assert!(next_packet(&mut data, &mut interrupt).is_err());
    })
    .await
    .unwrap();
}
