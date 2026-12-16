use super::*;

#[tokio::test]
async fn preloaded_recording_survives_handoff_and_replay_without_provider_calls() {
    let remote = remote(Filters::default());
    let bank = Bank::default();
    let audio = Arc::new(Audio::new());
    let source = Segments(audio.clone());
    let prepared = bank.prepare(source.clone());
    assert!(!complete(&prepared));
    preload(&remote, &prepared).await.unwrap();
    assert_eq!(audio.calls(), 2);
    assert!(complete(&prepared) && bank.cached(&source));
    let active = bank.activate(source.clone());
    assert_eq!(prepared, active);
    assert_eq!(bank.activate(active.clone()), active);
    spawn_blocking(move || {
        let (_sender, interrupt) = interrupt();
        let mut reader = Reader::open(&remote, interrupt, &active, Arc::default()).unwrap();
        reader.prime(0).unwrap();
        let mut bytes = [0; 8];
        reader.read_exact(&mut bytes).unwrap();
        assert_eq!(&bytes, b"abcdefgh");
        reader.rewind().unwrap();
        reader.read_exact(&mut bytes).unwrap();
        assert_eq!(&bytes, b"abcdefgh");
    })
    .await
    .unwrap();
    assert_eq!(audio.calls(), 2);
    bank.clear();
    assert!(!bank.cached(&source));
    assert_ne!(prepared, bank.prepare(source));
}

#[tokio::test]
async fn replacing_next_does_not_evict_current_or_mix_sources_with_identical_urls() {
    let bank = Bank::default();
    let remote = remote(Filters::default());
    let source = || Segments(Arc::new(Audio::new()));
    let current = source();
    let next = source();
    let replacement = source();
    preload(&remote, &bank.activate(current.clone()))
        .await
        .unwrap();
    preload(&remote, &bank.prepare(next.clone())).await.unwrap();
    assert!(bank.cached(&current) && bank.cached(&next));
    assert!(!bank.cached(&replacement));
    let updated = bank.prepare(replacement.clone());
    assert!(bank.cached(&current) && !bank.cached(&next));
    assert_eq!(bank.activate(replacement), updated);
    assert!(!format!("{bank:?}").contains("private"));
}

#[tokio::test]
async fn priming_fills_the_remaining_chunks_without_a_preview_or_decoder_read() {
    spawn_blocking(|| {
        let (reader, _sender, rx) = ranges();
        let mut reader = Reader {
            source: Bank::default().activate(reader.source),
            ..reader
        };
        reader.prime(0).unwrap();
        let (offset, reply) = rx.recv_timeout(DEADLINE).unwrap();
        assert_eq!(offset, RANGE as u64);
        assert!(!complete(&reader.source));
        let chunk = Chunk {
            offset,
            data: vec![7; RANGE].into(),
        };
        assert!(reply.send(Ok(chunk)).is_ok());
        Handle::current().block_on(async {
            tokio::time::timeout(DEADLINE, &mut reader.preload.as_mut().unwrap().0)
                .await
                .unwrap()
                .unwrap()
                .unwrap();
        });
        assert!(complete(&reader.source));
        reader.seek(SeekFrom::Start(offset)).unwrap();
        let mut bytes = [0; 4];
        reader.read_exact(&mut bytes).unwrap();
        assert_eq!(bytes, [7; 4]);
        assert!(rx.try_recv().is_err());
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn dropping_a_primed_reader_cancels_the_inflight_download() {
    spawn_blocking(|| {
        let (reader, _sender, rx) = ranges();
        let mut reader = Reader {
            source: Bank::default().activate(reader.source),
            ..reader
        };
        reader.prime(0).unwrap();
        let (_, reply) = rx.recv_timeout(DEADLINE).unwrap();
        drop(reader);
        expect_cancelled(reply);
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn taking_over_an_inflight_prefetch_keeps_only_completed_chunks() {
    let remote = remote(Filters::default());
    let bank = Bank::default();
    let (tx, rx) = mpsc::channel();
    let original = Segments(Arc::new(Ranges(tx)));
    let prepared = bank.prepare(original.clone());
    let mut load = Box::pin(preload(&remote, &prepared));
    assert!(futures::poll!(&mut load).is_pending());
    let (offset, reply) = rx.try_recv().unwrap();
    assert_eq!(offset, RANGE as u64);
    drop(load);
    assert!(reply.is_closed());
    let active = bank.activate(original);
    assert!(!complete(&active));
    assert_eq!(active.0.buffered_bytes(), Some(offset));
    let mut load = Box::pin(preload(&remote, &active));
    assert!(futures::poll!(&mut load).is_pending());
    let (resume, reply) = rx.try_recv().unwrap();
    assert_eq!(resume, offset);
    let tail = Chunk {
        offset,
        data: vec![3; RANGE].into(),
    };
    assert!(reply.send(Ok(tail)).is_ok());
    load.await.unwrap();
    assert!(complete(&active));
}

#[tokio::test]
async fn failed_prefetch_keeps_valid_chunks_but_never_reports_a_complete_cache() {
    let remote = remote(Filters::default());
    let audio = Arc::new(Audio {
        respond: |offset| match offset {
            0 => Ok(Chunk {
                offset,
                data: Arc::from(*b"abcd"),
            }),
            _ => Err("offline".into()),
        },
        ..Audio::new()
    });
    let source = Bank::default().prepare(Segments(audio.clone()));
    assert!(preload(&remote, &source).await.is_err());
    assert!(!complete(&source));
    assert_eq!(&*source.read(0).await.unwrap().data, b"abcd");
    assert_eq!(audio.calls(), 2);
}

#[tokio::test]
async fn updated_filters_apply_to_previously_completed_recordings() {
    let bank = Bank::default();
    let source = bank.prepare(Segments(Arc::new(Audio::new())));
    preload(&remote(Filters::default()), &source).await.unwrap();
    let blocked = remote(Filters::default().with(Block));
    assert!(preload(&blocked, &source).await.is_err());
    spawn_blocking(move || {
        let (_sender, interrupt) = interrupt();
        assert!(Reader::open(&blocked, interrupt, &source, Arc::default()).is_err());
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn cached_playback_never_waits_for_a_filter_download() {
    struct Offline;

    impl RequestFilter for Offline {
        fn blocked(&self, _: &str, _: &str, _: &str, _: &str) -> bool {
            false
        }

        fn refresh(&self, _: bool) -> BoxFuture<'_, Result<(), String>> {
            panic!("unexpected network request")
        }
    }

    let source = Bank::default().prepare(Segments(Arc::new(Audio::new())));
    preload(&remote(Filters::default()), &source).await.unwrap();
    let offline = remote(Filters::default().with(Offline));
    preload(&offline, &source).await.unwrap();
    spawn_blocking(move || {
        let (_sender, interrupt) = interrupt();
        let mut reader = Reader::open(&offline, interrupt, &source, Arc::default()).unwrap();
        reader.prime(0).unwrap();
    })
    .await
    .unwrap();
}
