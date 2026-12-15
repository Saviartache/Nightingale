use super::*;
use crate::core::engine::native::Request;
use std::io::{Read, Seek, SeekFrom};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::runtime::Handle;
use tokio::sync::watch;

pub(super) const LIMIT: Duration = Duration::from_secs(5);

pub(super) async fn setup() -> (Remote, TcpListener, Url) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let client = Client::builder().no_proxy().timeout(LIMIT).build().unwrap();
    let url = Url::parse(&format!("http://{}/clip", listener.local_addr().unwrap())).unwrap();
    (Remote::new(client, Filters::default()), listener, url)
}

pub(super) async fn accept(listener: &TcpListener) -> (TcpStream, String) {
    let (mut socket, _) = tokio::time::timeout(LIMIT, listener.accept())
        .await
        .unwrap()
        .unwrap();
    let mut request = Vec::new();
    while !request.ends_with(b"\r\n\r\n") {
        request.push(socket.read_u8().await.unwrap());
        assert!(request.len() < 4096);
    }
    (socket, String::from_utf8(request).unwrap().to_lowercase())
}

fn read(remote: &Remote, url: &Url) -> Vec<u8> {
    let (_commands, requests) = watch::channel(Request::default());
    let interrupt = Interrupt::new(Handle::current(), requests, 0);
    let slot = remote.cache.slot("test", url.clone());
    let mut reader = remote.reader(interrupt, slot, Arc::default()).unwrap();
    let mut bytes = Vec::new();
    if let Some(mut clip) = reader.small_clip().unwrap() {
        clip.seek(SeekFrom::Start(0)).unwrap();
        Read::read_to_end(&mut clip, &mut bytes).unwrap();
    } else {
        reader.read_to_end(&mut bytes).unwrap();
    }
    bytes
}

async fn warm_prefix(remote: &Remote, slot: Slot) -> Result<(), String> {
    let response = remote.request(slot.url()).await?;
    let meta = Meta::read(&response)?;
    remote.prefix(slot, response, meta).await
}

#[tokio::test]
async fn prefetched_clip_and_replay_work_after_server_shutdown() {
    let (remote, listener, url) = setup().await;
    let server = tokio::spawn(async move {
        let (mut socket, _) = accept(&listener).await;
        socket
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\nRIFF")
            .await
            .unwrap();
    });
    remote
        .load(remote.cache.slot("test", url.clone()), false)
        .await
        .unwrap();
    server.await.unwrap();
    tokio::task::spawn_blocking(move || {
        assert_eq!(read(&remote, &url), b"RIFF");
        assert_eq!(read(&remote, &url), b"RIFF");
        remote.clear();
        assert!(remote.cache.slot("test", url).cached().is_none());
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn cold_playback_is_captured_and_the_lru_is_bounded_per_provider() {
    let (remote, listener, url) = setup().await;
    let server = tokio::spawn(async move {
        let (mut socket, _) = accept(&listener).await;
        socket
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 327680\r\n\r\n")
            .await
            .unwrap();
        socket.write_all(&vec![5; 327_680]).await.unwrap();
    });
    tokio::task::spawn_blocking(move || {
        assert_eq!(read(&remote, &url), vec![5; 327_680]);
        assert_eq!(read(&remote, &url), vec![5; 327_680]);
        let cache = &remote.cache;
        let current = cache.slot("test", url.clone());
        let clip = current.cached().unwrap();
        assert!(cache.slot("other", url.clone()).cached().is_none());
        for id in ["a", "b", "c", "d"] {
            cache.slot(id, url.clone()).save(clip.clone());
        }
        assert!(current.cached().is_some());
        cache.slot("e", url.clone()).save(clip.clone());
        assert!(cache.slot("a", url).cached().is_none());
        assert!(current.cached().is_some());
        remote.clear();
        current.save(clip);
        assert!(current.cached().is_none());
    })
    .await
    .unwrap();
    server.await.unwrap();
}

#[tokio::test]
async fn repeat_can_warm_before_the_cold_reader_finishes() {
    let (remote, listener, url) = setup().await;
    let server = tokio::spawn(async move {
        let (mut socket, _) = accept(&listener).await;
        drop(listener);
        let head = b"HTTP/1.1 200 OK\r\nAccept-Ranges: bytes\r\nContent-Length: 1048580\r\nETag: \"v1\"\r\n\r\n";
        socket.write_all(head).await.unwrap();
        socket.write_all(&vec![9; PREFIX]).await.unwrap();
        socket.write_all(b"tail").await.unwrap();
    });
    tokio::task::spawn_blocking(move || {
        let (_commands, requests) = watch::channel(Request::default());
        let runtime = Handle::current();
        let interrupt = Interrupt::new(runtime.clone(), requests, 0);
        let slot = || remote.cache.slot("test", url.clone());
        let mut reader = remote.reader(interrupt, slot(), Arc::default()).unwrap();
        reader.read_exact(&mut vec![0; PREFIX]).unwrap();
        assert_eq!(slot().cached().unwrap().bytes.len(), PREFIX);
        runtime.block_on(remote.load(slot(), false)).unwrap();
        let mut tail = [0; 4];
        reader.read_exact(&mut tail).unwrap();
        assert_eq!(&tail, b"tail");
        reader.seek(SeekFrom::Start(0)).unwrap();
        reader.read_exact(&mut tail).unwrap();
        assert_eq!(tail, [9; 4]);
        slot().forget();
        drop(reader);
        assert!(slot().cached().is_none());
    })
    .await
    .unwrap();
    server.await.unwrap();
}

#[tokio::test]
async fn unseekable_response_is_handed_off_once_without_reconnecting() {
    let (remote, listener, url) = setup().await;
    let server = tokio::spawn(async move {
        let (mut socket, _) = accept(&listener).await;
        socket
            .write_all(b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\nRIFF")
            .await
            .unwrap();
    });
    let slot = remote.cache.slot("test", url.clone());
    remote
        .load(remote.cache.slot("test", url.clone()), false)
        .await
        .unwrap();
    assert!(slot.staged());
    server.await.unwrap();
    let data = tokio::task::spawn_blocking(move || read(&remote, &url))
        .await
        .unwrap();
    assert_eq!(data, b"RIFF");
    assert!(!slot.staged());
    assert!(slot.cached().is_none());
}

#[tokio::test]
async fn dropping_a_transfer_releases_the_connection_and_never_publishes_partial_data() {
    let (remote, listener, url) = setup().await;
    let slot = remote.cache.slot("test", url.clone());
    let job = tokio::spawn(async move { remote.load(remote.cache.slot("test", url), false).await });
    let (mut socket, _) = accept(&listener).await;
    socket
        .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 10000\r\n\r\nRIFF")
        .await
        .unwrap();
    job.abort();
    assert!(job.await.unwrap_err().is_cancelled());
    let closed = tokio::time::timeout(LIMIT, socket.read_u8()).await.unwrap();
    assert!(closed.is_err());
    assert!(!slot.staged());
    assert!(slot.cached().is_none());
}

#[tokio::test]
async fn partial_prefix_resumes_exactly_once_using_its_validator() {
    let (remote, listener, url) = setup().await;
    let server = tokio::spawn(async move {
        let (mut socket, _) = accept(&listener).await;
        let length = PREFIX + 4;
        let head = format!(
            "HTTP/1.1 200 OK\r\nAccept-Ranges: bytes\r\nContent-Length: {length}\r\nETag: \"v1\"\r\n\r\n"
        );
        socket.write_all(head.as_bytes()).await.unwrap();
        socket.write_all(&vec![3; PREFIX]).await.unwrap();
        drop(socket);
        let (mut socket, headers) = accept(&listener).await;
        assert!(headers.contains(&format!("range: bytes={PREFIX}-\r\n")));
        assert!(headers.contains("if-range: \"v1\"\r\n"));
        let tail = format!(
            "HTTP/1.1 206 Partial Content\r\nContent-Length: 4\r\nETag: \"v1\"\r\n\
             Content-Range: bytes {PREFIX}-{}/{length}\r\n\r\nnext",
            length - 1
        );
        socket.write_all(tail.as_bytes()).await.unwrap();
    });
    warm_prefix(&remote, remote.cache.slot("test", url.clone()))
        .await
        .unwrap();
    let data = tokio::task::spawn_blocking(move || read(&remote, &url))
        .await
        .unwrap();
    assert_eq!(data.len(), PREFIX + 4);
    assert!(data[..PREFIX].iter().all(|n| *n == 3));
    assert_eq!(&data[PREFIX..], b"next");
    server.await.unwrap();
}

#[tokio::test]
async fn playback_claims_in_flight_bytes_without_waiting_for_the_full_prefix() {
    let (remote, listener, url) = setup().await;
    let slot = remote.cache.slot("test", url.clone());
    let worker = remote.clone();
    let target = remote.cache.slot("test", url.clone());
    let job = tokio::spawn(async move { warm_prefix(&worker, target).await });
    let (mut socket, _) = accept(&listener).await;
    let start = 64 * 1024;
    let head = b"HTTP/1.1 200 OK\r\nAccept-Ranges: bytes\r\nContent-Length: 1048580\r\nETag: \"v1\"\r\n\r\n";
    socket.write_all(head).await.unwrap();
    socket.write_all(&vec![4; start]).await.unwrap();
    tokio::time::timeout(LIMIT, async {
        while !slot.staged() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    assert!(slot.cached().is_none());
    job.abort();
    assert!(job.await.unwrap_err().is_cancelled());
    drop(socket);
    let server = tokio::spawn(async move {
        let (mut socket, headers) = accept(&listener).await;
        assert!(headers.contains("range: bytes=65536-\r\n"));
        assert!(headers.contains("if-range: \"v1\"\r\n"));
        let tail = b"HTTP/1.1 206 Partial Content\r\nContent-Length: 983044\r\nETag: \"v1\"\r\n\
                     Content-Range: bytes 65536-1048579/1048580\r\n\r\n";
        socket.write_all(tail).await.unwrap();
        socket.write_all(&vec![2; 983_044]).await.unwrap();
    });
    let data = tokio::task::spawn_blocking(move || read(&remote, &url))
        .await
        .unwrap();
    assert_eq!(data.len(), 1_048_580);
    assert!(data[..start].iter().all(|n| *n == 4));
    assert!(data[start..].iter().all(|n| *n == 2));
    server.await.unwrap();
}

#[tokio::test]
async fn an_interrupted_response_discards_the_provisional_prefix() {
    let (remote, listener, url) = setup().await;
    let slot = remote.cache.slot("test", url.clone());
    let server = tokio::spawn(async move {
        let (mut socket, _) = accept(&listener).await;
        let head = b"HTTP/1.1 200 OK\r\nAccept-Ranges: bytes\r\nContent-Length: 1048580\r\nETag: \"v1\"\r\n\r\n";
        socket.write_all(head).await.unwrap();
        socket.write_all(&vec![5; 131_072]).await.unwrap();
    });
    assert!(
        warm_prefix(&remote, remote.cache.slot("test", url))
            .await
            .is_err()
    );
    server.await.unwrap();
    assert!(!slot.staged());
    assert!(slot.cached().is_none());
}
