use super::*;
use crate::core::engine::request::Request;
use std::io::{Read, Seek, SeekFrom};
use tokio::io::AsyncWriteExt;
use tokio::runtime::Handle;
use tokio::sync::watch;

use super::prefetch_tests::{LIMIT, accept, setup};

#[cfg(feature = "catalog")]
#[tokio::test]
async fn preview_reads_a_growing_http_recording_before_eof_and_cancels_independently() {
    use crate::core::engine::Preview;

    let (remote, listener, url) = setup().await;
    let mut wav = crate::library::tests::wav();
    let size = PREFIX as u32;
    wav[4..8].copy_from_slice(&(size + 36).to_le_bytes());
    wav[40..44].copy_from_slice(&size.to_le_bytes());
    wav[44..46].copy_from_slice(&16384i16.to_le_bytes());
    wav.resize(44 + 32 * 1024, 0);
    let first = wav.len();
    let (ready, start) = tokio::sync::oneshot::channel();
    let (stopped, cancelled) = tokio::sync::oneshot::channel();
    let session = Session::default();
    let active = session.clone();
    let play = tokio::task::spawn_blocking(move || {
        let (_commands, requests) = watch::channel(Request::default());
        let interrupt = Interrupt::new(Handle::current(), requests, 0);
        let slot = remote.cache.slot("test", url.clone());
        let (mut original, _) = remote
            .input(interrupt.clone(), slot, &active, Arc::default())
            .unwrap();
        let source = PlaybackSource::Direct("test", url.into());
        let mut preview = Preview::new(&source, &remote, &active, interrupt).unwrap();
        let guard = preview.cancel_on_drop();
        let mut decoder = preview.decode().unwrap();
        assert_eq!(decoder.next(), Some(0.5));
        ready.send(guard).unwrap();
        assert!(decoder.count() < PREFIX / 2);
        assert_eq!(original.stream_position().unwrap(), 0);
        stopped.send(()).unwrap();
        original.seek(SeekFrom::End(-2)).unwrap();
        let mut bytes = [0; 2];
        original.read_exact(&mut bytes).unwrap();
        assert_eq!(bytes, [7; 2]);
    });
    let (mut socket, _) = accept(&listener).await;
    drop(listener);
    let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", 44 + PREFIX);
    socket.write_all(head.as_bytes()).await.unwrap();
    socket.write_all(&wav).await.unwrap();
    let guard = tokio::time::timeout(LIMIT, start).await.unwrap().unwrap();
    assert!(!session.complete());
    drop(guard);
    tokio::time::timeout(LIMIT, cancelled)
        .await
        .unwrap()
        .unwrap();
    socket
        .write_all(&vec![7; 44 + PREFIX - first])
        .await
        .unwrap();
    tokio::time::timeout(LIMIT, play).await.unwrap().unwrap();
    assert!(session.complete());
}

#[cfg(feature = "catalog")]
#[tokio::test]
async fn preview_can_decode_the_end_while_the_playback_cursor_is_at_the_start() {
    use crate::core::engine::Preview;

    let (remote, listener, url) = setup().await;
    let mut wav = crate::library::tests::wav();
    let size = PREFIX as u32 + 2;
    wav[4..8].copy_from_slice(&(size + 36).to_le_bytes());
    wav[40..44].copy_from_slice(&size.to_le_bytes());
    wav.resize(44 + PREFIX, 0);
    wav.extend_from_slice(&16384i16.to_le_bytes());
    let server = tokio::spawn(async move {
        let (mut socket, _) = accept(&listener).await;
        let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", wav.len());
        socket.write_all(head.as_bytes()).await.unwrap();
        socket.write_all(&wav).await.unwrap();
    });
    tokio::task::spawn_blocking(move || {
        let (_commands, requests) = watch::channel(Request::default());
        let interrupt = Interrupt::new(Handle::current(), requests, 0);
        let slot = remote.cache.slot("test", url.clone());
        let session = Session::default();
        let (mut input, _) = remote
            .input(interrupt.clone(), slot, &session, Arc::default())
            .unwrap();
        Handle::current().block_on(session.finished()).unwrap();
        let source = PlaybackSource::Direct("test", url.into());
        let preview = Preview::new(&source, &remote, &session, interrupt).unwrap();
        assert_eq!(preview.decode().unwrap().last(), Some(0.5));
        assert!(!preview.failed());
        assert_eq!(input.stream_position().unwrap(), 0);
    })
    .await
    .unwrap();
    server.await.unwrap();
}

#[tokio::test]
async fn playback_starts_before_eof_and_download_finishes_without_decoder_reads() {
    let (remote, listener, url) = setup().await;
    let slot = remote.cache.slot("test", url.clone());
    let session = Session::default();
    let active = session.clone();
    let playback = remote.clone();
    let read = tokio::task::spawn_blocking(move || {
        let (_commands, requests) = watch::channel(Request::default());
        let interrupt = Interrupt::new(Handle::current(), requests, 0);
        let (mut input, size) = playback
            .input(interrupt, slot, &active, Arc::default())
            .unwrap();
        assert_eq!(size, Some(1_048_580));
        let mut bytes = [0; 4];
        input.read_exact(&mut bytes).unwrap();
        assert_eq!(&bytes, b"head");
        input
    });
    let (mut socket, _) = accept(&listener).await;
    drop(listener);
    socket
        .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 1048580\r\n\r\nhead")
        .await
        .unwrap();
    let mut input = tokio::time::timeout(LIMIT, read).await.unwrap().unwrap();
    assert!(!session.complete());
    socket.write_all(&vec![7; PREFIX]).await.unwrap();
    drop(socket);
    tokio::time::timeout(LIMIT, session.finished())
        .await
        .unwrap()
        .unwrap();
    assert!(session.complete());
    let cached = remote.cache.slot("test", url).cached().unwrap();
    assert_eq!(cached.bytes.len(), PREFIX + 4);
    tokio::task::spawn_blocking(move || {
        input.seek(SeekFrom::End(-2)).unwrap();
        let mut tail = [0; 2];
        input.read_exact(&mut tail).unwrap();
        assert_eq!(tail, [7; 2]);
        input.rewind().unwrap();
        input.read_exact(&mut tail).unwrap();
        assert_eq!(&tail, b"he");
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn preloaded_recording_without_ranges_is_replayable_offline() {
    let (remote, listener, url) = setup().await;
    let server = tokio::spawn(async move {
        let (mut socket, _) = accept(&listener).await;
        drop(listener);
        socket
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2097152\r\n\r\n")
            .await
            .unwrap();
        socket.write_all(&vec![6; 2 * PREFIX]).await.unwrap();
    });
    let slot = remote.cache.slot("test", url.clone());
    remote.load(slot, true).await.unwrap();
    server.await.unwrap();
    tokio::task::spawn_blocking(move || {
        for _ in 0..2 {
            let (_commands, requests) = watch::channel(Request::default());
            let interrupt = Interrupt::new(Handle::current(), requests, 0);
            let session = Session::default();
            let slot = remote.cache.slot("test", url.clone());
            let (mut input, size) = remote
                .input(interrupt, slot, &session, Arc::default())
                .unwrap();
            assert!(session.complete());
            assert_eq!(size, Some((2 * PREFIX) as u64));
            let mut data = Vec::new();
            input.read_to_end(&mut data).unwrap();
            assert_eq!(data, vec![6; 2 * PREFIX]);
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn claiming_a_prefetch_keeps_its_socket_and_bytes_across_seeks() {
    let (remote, listener, url) = setup().await;
    let slot = remote.cache.slot("test", url.clone());
    let job = tokio::spawn({
        let next = remote.clone();
        let slot = slot.clone();
        async move { next.load(slot, true).await }
    });
    let (mut socket, _) = accept(&listener).await;
    drop(listener);
    socket
        .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 8\r\n\r\nhead")
        .await
        .unwrap();
    let session = Session::default();
    tokio::time::timeout(LIMIT, async {
        loop {
            if let Some(loading) = slot.loading() {
                session.attach(loading);
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    job.abort();
    assert!(job.await.unwrap_err().is_cancelled());
    remote.cancel_staged();
    let play = tokio::task::spawn_blocking(move || {
        for _ in 0..2 {
            let (_commands, requests) = watch::channel(Request::default());
            let interrupt = Interrupt::new(Handle::current(), requests, 0);
            let (mut input, _) = remote
                .input(interrupt, slot.clone(), &session, Arc::default())
                .unwrap();
            let mut data = [0; 8];
            input.read_exact(&mut data).unwrap();
            assert_eq!(&data, b"headtail");
        }
    });
    socket.write_all(b"tail").await.unwrap();
    drop(socket);
    tokio::time::timeout(LIMIT, play).await.unwrap().unwrap();
}

#[tokio::test]
async fn interrupted_shared_recording_requires_the_original_exact_tail_before_caching() {
    for (tag, start, caching, valid) in [
        ("initial", 4, "public", true),
        ("changed", 4, "public", false),
        ("initial", 3, "public", false),
        ("initial", 4, "no-store", false),
    ] {
        let (remote, listener, url) = setup().await;
        let slot = remote.cache.slot("test", url);
        let server = tokio::spawn(async move {
            let (mut socket, _) = accept(&listener).await;
            socket
                .write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 8\r\nETag: \"initial\"\r\n\
                      Accept-Ranges: bytes\r\nConnection: close\r\n\r\nhead",
                )
                .await
                .unwrap();
            drop(socket);
            let (mut socket, headers) = accept(&listener).await;
            assert!(headers.contains("range: bytes=4-\r\n"));
            assert!(headers.contains("if-range: \"initial\"\r\n"));
            let reply = format!(
                "HTTP/1.1 206 Partial Content\r\nContent-Length: 4\r\nETag: \"{tag}\"\r\n\
                 Content-Range: bytes {start}-7/8\r\nCache-Control: {caching}\r\n\r\ntail"
            );
            socket.write_all(reply.as_bytes()).await.unwrap();
        });
        let result = tokio::time::timeout(LIMIT, remote.load(slot.clone(), true))
            .await
            .unwrap();
        assert_eq!(result.is_ok(), valid);
        server.await.unwrap();
        if valid {
            assert_eq!(slot.cached().unwrap().as_ref(), b"headtail");
        } else {
            assert!(slot.cached().is_none());
        }
    }
}

#[tokio::test]
async fn truncated_transfer_plays_its_prefix_then_fails_without_poisoning_cache() {
    let (remote, listener, url) = setup().await;
    let server = tokio::spawn(async move {
        let (mut socket, _) = accept(&listener).await;
        socket
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 4096\r\n\r\nhead")
            .await
            .unwrap();
    });
    tokio::task::spawn_blocking(move || {
        let (_commands, requests) = watch::channel(Request::default());
        let interrupt = Interrupt::new(Handle::current(), requests, 0);
        let slot = remote.cache.slot("test", url);
        let session = Session::default();
        let failed = Arc::new(AtomicBool::new(false));
        let (mut input, _) = remote
            .input(interrupt, slot.clone(), &session, failed.clone())
            .unwrap();
        let mut data = Vec::new();
        assert!(input.read_to_end(&mut data).is_err());
        assert_eq!(data, b"head");
        assert!(failed.load(std::sync::atomic::Ordering::Relaxed));
        assert!(!session.complete());
        assert!(slot.cached().is_none());
    })
    .await
    .unwrap();
    server.await.unwrap();
}

#[tokio::test]
async fn early_preload_never_retains_unbounded_oversize_or_no_store_responses() {
    for fields in [
        "Connection: close".to_string(),
        format!("Content-Length: {}", MAX_RECORDING + 1),
        "Content-Length: 4\r\nCache-Control: private, NO-STORE".to_string(),
    ] {
        let (remote, listener, url) = setup().await;
        let server = tokio::spawn(async move {
            let (mut socket, _) = accept(&listener).await;
            let head = format!("HTTP/1.1 200 OK\r\n{fields}\r\n\r\nhead");
            socket.write_all(head.as_bytes()).await.unwrap();
        });
        let slot = remote.cache.slot("test", url);
        remote.load(slot.clone(), true).await.unwrap();
        server.await.unwrap();
        assert!(slot.cached().is_none());
        assert!(slot.loading().is_none());
        assert!(!slot.staged());
    }
}
