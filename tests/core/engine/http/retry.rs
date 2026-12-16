use super::super::prefetch_tests::{accept, setup};
use super::*;
use tokio::sync::oneshot;

const DENIED: &[u8] =
    b"HTTP/1.1 403 Forbidden\r\nConnection: close\r\nContent-Length: 4\r\n\r\noops";

#[tokio::test]
async fn youtube_preload_retries_open_and_resumes_the_exact_missing_bytes() {
    let (remote, listener, url) = setup().await;
    let slot = remote.cache.slot("youtube", url);
    let server = tokio::spawn(async move {
        let prefix = b"HTTP/1.1 200 OK\r\nContent-Length: 8\r\nETag: \"same\"\r\n\
                       Accept-Ranges: bytes\r\nConnection: close\r\n\r\nhead";
        let tail = b"HTTP/1.1 206 Partial Content\r\nContent-Length: 4\r\nETag: \"same\"\r\n\
                     Content-Range: bytes 4-7/8\r\n\r\ntail";
        for reply in [DENIED, prefix] {
            let (mut socket, headers) = accept(&listener).await;
            assert!(!headers.contains("range:"));
            socket.write_all(reply).await.unwrap();
        }
        for reply in [DENIED, DENIED, tail] {
            let (mut socket, headers) = accept(&listener).await;
            assert!(headers.contains("range: bytes=4-\r\n"));
            assert!(headers.contains("if-range: \"same\"\r\n"));
            socket.write_all(reply).await.unwrap();
        }
    });
    tokio::time::timeout(LIMIT, remote.load(slot.clone(), true))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(slot.cached().unwrap().as_ref(), b"headtail");
    server.await.unwrap();
}

#[tokio::test]
async fn youtube_retries_before_the_prefix_runs_out_and_rejects_changed_seek_data() {
    let (remote, listener, url) = setup().await;
    let slot = remote.cache.slot("youtube", url);
    let (_, initial) = clip_response(
        b"HTTP/1.1 200 OK\r\nContent-Length: 131076\r\nETag: \"same\"\r\nAccept-Ranges: bytes\r\n\r\n",
    )
    .await;
    slot.save(Clip {
        meta: Meta::read(&initial).unwrap(),
        bytes: Arc::new(vec![3; 131072]),
    });
    let (ready, continue_reading) = oneshot::channel();
    let read = tokio::task::spawn_blocking(move || {
        let (_commands, requests) = watch::channel(Request::default());
        let interrupt = Interrupt::new(Handle::current(), requests, 0);
        let mut reader = remote.reader(interrupt, slot, Arc::default()).unwrap();
        let mut bytes = vec![0; 65536];
        reader.read_exact(&mut bytes).unwrap();
        assert!(bytes.iter().all(|&b| b == 3));
        continue_reading.blocking_recv().unwrap();
        reader.read_exact(&mut bytes).unwrap();
        assert!(bytes.iter().all(|&b| b == 3));
        reader.read_exact(&mut bytes[..4]).unwrap();
        assert_eq!(&bytes[..4], b"tail");
        let error = reader.seek(SeekFrom::Start(131074)).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    });
    let tail = b"HTTP/1.1 206 Partial Content\r\nContent-Length: 4\r\nETag: \"same\"\r\n\
                 Content-Range: bytes 131072-131075/131076\r\n\r\ntail";
    for reply in [DENIED, tail] {
        let (mut socket, headers) = accept(&listener).await;
        assert!(headers.contains("range: bytes=131072-\r\n"));
        assert!(headers.contains("if-range: \"same\"\r\n"));
        socket.write_all(reply).await.unwrap();
    }
    ready.send(()).unwrap();
    let changed = b"HTTP/1.1 206 Partial Content\r\nContent-Length: 2\r\nETag: \"other\"\r\n\
                    Content-Range: bytes 131074-131075/131076\r\n\r\nno";
    for reply in [DENIED, changed] {
        let (mut socket, headers) = accept(&listener).await;
        assert!(headers.contains("range: bytes=131074-\r\n"));
        assert!(headers.contains("if-range: \"same\"\r\n"));
        socket.write_all(reply).await.unwrap();
    }
    tokio::time::timeout(LIMIT, read).await.unwrap().unwrap();
}

#[tokio::test]
async fn opening_youtube_can_be_cancelled_during_backoff() {
    let (remote, listener, url) = setup().await;
    let slot = remote.cache.slot("youtube", url);
    let (commands, requests) = watch::channel(Request::default());
    let read = tokio::task::spawn_blocking(move || {
        let interrupt = Interrupt::new(Handle::current(), requests, 0);
        remote
            .reader(interrupt, slot, Arc::default())
            .err()
            .unwrap()
    });
    let (mut socket, _) = accept(&listener).await;
    socket.write_all(DENIED).await.unwrap();
    drop(socket);
    let (mut socket, _) = accept(&listener).await;
    socket
        .write_all(b"HTTP/1.1 403 Forbidden\r\nRetry-After: 30\r\nContent-Length: 0\r\n\r\n")
        .await
        .unwrap();
    commands.send_modify(|request| request.revision += 1);
    let message = tokio::time::timeout(LIMIT, read).await.unwrap().unwrap();
    assert_eq!(message, "Воспроизведение прервано");
}

#[tokio::test]
async fn other_provider_denials_and_other_youtube_statuses_remain_terminal() {
    let unauthorized = b"HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\n\r\n";
    for (provider, response, code) in [("test", DENIED, "403"), ("youtube", unauthorized, "401")] {
        let (remote, listener, url) = setup().await;
        let slot = remote.cache.slot(provider, url);
        let server = tokio::spawn(async move {
            let (mut socket, _) = accept(&listener).await;
            socket.write_all(response).await.unwrap();
        });
        let error = remote.load(slot, true).await.unwrap_err();
        assert!(error.contains(code));
        server.await.unwrap();
    }
}
