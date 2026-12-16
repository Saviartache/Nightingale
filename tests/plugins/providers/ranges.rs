use super::*;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

#[test]
fn blocks_cover_each_byte_exactly_once_and_stop_at_eof() {
    let size = INITIAL_BUFFER + BLOCK + 17;
    for (pos, expected) in [
        (0, 0..32 * 1024),
        (PREFIX - 1, 0..PREFIX),
        (PREFIX, PREFIX..INITIAL_BUFFER),
        (INITIAL_BUFFER - 1, PREFIX..INITIAL_BUFFER),
        (INITIAL_BUFFER, INITIAL_BUFFER..INITIAL_BUFFER + BLOCK),
        (
            INITIAL_BUFFER + BLOCK - 1,
            INITIAL_BUFFER..INITIAL_BUFFER + BLOCK,
        ),
        (size - 1, INITIAL_BUFFER + BLOCK..size),
    ] {
        assert_eq!(bounds(pos, size), Some(expected));
    }
    assert_eq!(bounds(0, 17), Some(0..17));
    assert_eq!(bounds(PREFIX, PREFIX + 1), Some(PREFIX..PREFIX + 1));
    assert_eq!(bounds(17, 17), None);
    assert_eq!(bounds(u64::MAX, 17), None);
    assert_eq!(bounds(0, 0), None);
}

async fn server(response: &'static [u8]) -> (Audio, tokio::task::JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = Url::parse(&format!("http://{}/audio", listener.local_addr().unwrap())).unwrap();
    let task = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut bytes = vec![];
        while !bytes.ends_with(b"\r\n\r\n") {
            bytes.push(socket.read_u8().await.unwrap());
            assert!(bytes.len() < 4096);
        }
        socket.write_all(response).await.unwrap();
        String::from_utf8(bytes).unwrap().to_lowercase()
    });
    let audio = Audio {
        client: Client::builder().no_proxy().build().unwrap(),
        url,
        size: 12,
        duration: None,
        recording: None,
        prefix: OnceCell::new(),
    };
    (audio, task)
}

#[tokio::test]
async fn first_block_is_reused_and_partial_reads_require_exact_boundaries() {
    let (audio, task) = server(
        b"HTTP/1.1 206 Partial Content\r\nContent-Type: audio/mp4\r\nContent-Length: 12\r\nContent-Range: bytes 0-11/12\r\n\r\n1234ftypabcd",
    )
    .await;
    let chunk = audio.chunk(0).await.unwrap();
    let request = task.await.unwrap();
    assert!(request.contains("range: bytes=0-11\r\n"));
    assert!(request.contains("accept-encoding: identity\r\n"));
    let cached = audio.chunk(11).await.unwrap();
    assert!(Arc::ptr_eq(&chunk.data, &cached.data));
    assert!(audio.chunk(12).await.is_err());

    let (audio, task) = server(
        b"HTTP/1.1 206 Partial Content\r\nContent-Type: audio/mp4\r\nContent-Length: 4\r\nContent-Range: bytes 8-11/12\r\n\r\nabcd",
    )
    .await;
    let tail = audio.fetch(8..12).await.unwrap();
    assert_eq!(tail.offset, 8);
    assert_eq!(&*tail.data, b"abcd");
    assert!(task.await.unwrap().contains("range: bytes=8-11\r\n"));
}

#[tokio::test]
async fn interrupted_body_retries_the_exact_range_without_mixing_bytes() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = Url::parse(&format!("http://{}/audio", listener.local_addr().unwrap())).unwrap();
    let task = tokio::spawn(async move {
        for data in ["xy", "abcd"] {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut bytes = vec![];
            while !bytes.ends_with(b"\r\n\r\n") {
                bytes.push(socket.read_u8().await.unwrap());
                assert!(bytes.len() < 4096);
            }
            let request = String::from_utf8(bytes).unwrap().to_lowercase();
            assert!(request.contains("range: bytes=8-11\r\n"));
            let reply = format!(
                "HTTP/1.1 206 Partial Content\r\nContent-Type: audio/mp4\r\nContent-Length: 4\r\nContent-Range: bytes 8-11/12\r\n\r\n{data}"
            );
            socket.write_all(reply.as_bytes()).await.unwrap();
        }
    });
    let audio = Audio {
        client: Client::builder().no_proxy().build().unwrap(),
        url,
        size: 12,
        duration: None,
        recording: None,
        prefix: OnceCell::new(),
    };
    let chunk = audio.fetch(8..12).await.unwrap();
    assert_eq!(chunk.offset, 8);
    assert_eq!(&*chunk.data, b"abcd");
    task.await.unwrap();
}

#[tokio::test]
async fn server_backoff_is_respected_without_resubmitting_the_request() {
    let (audio, task) =
        server(b"HTTP/1.1 503 Service Unavailable\r\nRetry-After: 30\r\nContent-Length: 0\r\n\r\n")
            .await;
    let error = audio.chunk(0).await.err().unwrap();
    assert!(matches!(error, SegmentError::Invalid(message) if message.contains("503")));
    task.await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn retry_budget_applies_to_the_whole_fragment_and_stops_on_invalid_data() {
    let mut attempts = 0;
    let start = tokio::time::Instant::now();
    let result: Result<(), _> = transfer::retry(|| {
        attempts += 1;
        std::future::ready(Err(SegmentError::Interrupted("reset".into())))
    })
    .await;
    assert!(matches!(result, Err(SegmentError::Interrupted(_))));
    assert_eq!(attempts, 3);
    assert_eq!(start.elapsed(), Duration::from_millis(800));
    let result: Result<(), _> = transfer::retry(|| {
        attempts += 1;
        std::future::ready(Err(SegmentError::Invalid(INVALID.into())))
    })
    .await;
    assert!(matches!(result, Err(SegmentError::Invalid(_))));
    assert_eq!(attempts, 4);
}

#[tokio::test]
async fn mismatched_ranges_truncation_and_http_errors_are_not_audio() {
    for reply in [
        &b"HTTP/1.1 206 Partial Content\r\nContent-Type: audio/mp4\r\nContent-Length: 4\r\nContent-Range: bytes 7-10/12\r\n\r\nabcd"[..],
        b"HTTP/1.1 206 Partial Content\r\nContent-Type: audio/mp4\r\nContent-Length: 4\r\nContent-Range: bytes 8-11/13\r\n\r\nabcd",
        b"HTTP/1.1 206 Partial Content\r\nContent-Type: audio/mp4\r\nContent-Range: bytes 8-11/12\r\n\r\nabc",
        b"HTTP/1.1 206 Partial Content\r\nContent-Type: text/html\r\nContent-Length: 4\r\nContent-Range: bytes 8-11/12\r\n\r\nabcd",
        b"HTTP/1.1 200 OK\r\nContent-Type: audio/mp4\r\nContent-Length: 4\r\n\r\nabcd",
    ] {
        let (audio, task) = server(reply).await;
        assert!(audio.fetch(8..12).await.is_err());
        task.await.unwrap();
    }
    let (audio, task) = server(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n").await;
    let error = audio.chunk(0).await.err().unwrap();
    assert!(matches!(error, SegmentError::Forbidden(None)));
    let error = error.to_string();
    assert!(error.contains("403"));
    assert!(!error.contains("http:"));
    task.await.unwrap();

    let (audio, task) =
        server(b"HTTP/1.1 403 Forbidden\r\nRetry-After: 30\r\nContent-Length: 0\r\n\r\n").await;
    assert!(matches!(
        audio.chunk(0).await,
        Err(SegmentError::Forbidden(Some(delay))) if delay == Duration::from_secs(30)
    ));
    task.await.unwrap();
}
