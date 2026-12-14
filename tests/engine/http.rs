use super::*;
use crate::{engine::native::Request, library::tests::wav};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::runtime::Handle;
use tokio::sync::watch;

const LIMIT: Duration = Duration::from_secs(5);

#[test]
fn malformed_tags_are_not_valid_resume_tokens() {
    assert!(network::strong_etag("\"valid-1\""));
    for tag in ["", "a", "\"", "W/\"weak\"", "\"invalid token\"", "\"a\"b\""] {
        assert!(!network::strong_etag(tag));
    }
}

#[tokio::test]
async fn short_audio_without_ranges_is_seekable_without_a_second_request() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let client = Client::builder().no_proxy().timeout(LIMIT).build().unwrap();
    let url = format!("http://{}/clip", listener.local_addr().unwrap());
    let task = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut bytes = vec![];
        while !bytes.ends_with(b"\r\n\r\n") {
            bytes.push(socket.read_u8().await.unwrap());
            assert!(bytes.len() < 4096);
        }
        let response = b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\nConnection: close\r\n\r\nRIFF";
        socket.write_all(response).await.unwrap();
    });
    let response = client.get(url).send().await.unwrap();
    let (_commands, requests) = watch::channel(Request::default());
    let interrupt = Interrupt::new(Handle::current(), requests, 0);
    tokio::task::spawn_blocking(move || {
        let mut reader =
            HttpReader::from_response(interrupt, client, response, Arc::default()).unwrap();
        assert_eq!(reader.seekable_len(), None);
        let mut clip = reader.small_clip().unwrap().unwrap();
        clip.seek(SeekFrom::End(-2)).unwrap();
        let mut bytes = [0; 2];
        Read::read_exact(&mut clip, &mut bytes).unwrap();
        assert_eq!(bytes, *b"FF");
    })
    .await
    .unwrap();
    task.await.unwrap();
}

const MODIFIED: &str = "Wed, 21 Oct 2015 07:28:00 GMT";

async fn server(listener: TcpListener, tag: &str, expected: &str) {
    let data = wav();
    for (offset, start) in [(0, 0), (44, 44), (1, 0)] {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut bytes = vec![];
        while !bytes.ends_with(b"\r\n\r\n") {
            bytes.push(socket.read_u8().await.unwrap());
            assert!(bytes.len() < 4096);
        }
        let headers = String::from_utf8(bytes).unwrap().to_lowercase();
        let status = if offset == 0 {
            "200 OK".to_owned()
        } else {
            assert!(headers.contains(&format!("range: bytes={offset}-\r\n")));
            assert!(headers.contains(&format!("if-range: {expected}\r\n").to_lowercase()));
            format!("206 Partial Content\r\nContent-Range: bytes {start}-171/172")
        };
        let header = format!(
            "HTTP/1.1 {status}\r\nAccept-Ranges: bytes\r\nContent-Length: {}\r\n\
             ETag: {tag}\r\nLast-Modified: {MODIFIED}\r\nConnection: close\r\n\r\n",
            data.len() - offset
        );
        socket.write_all(header.as_bytes()).await.unwrap();
        socket.write_all(&data[offset..]).await.unwrap();
    }
}

#[tokio::test]
async fn seek_preserves_bytes_and_checks_response_range() {
    check_range("\"test\"", "\"test\"").await;
}

#[tokio::test]
async fn seek_uses_last_modified_when_an_etag_is_unquoted_or_weak() {
    check_range("unquoted", MODIFIED).await;
    check_range("W/\"weak\"", MODIFIED).await;
}

async fn check_range(tag: &'static str, expected: &'static str) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/audio", listener.local_addr().unwrap());
    let client = Client::builder()
        .no_proxy()
        .read_timeout(LIMIT)
        .timeout(LIMIT)
        .build()
        .unwrap();
    let task = tokio::spawn(server(listener, tag, expected));
    let response = client.get(url).send().await.unwrap();
    let (_commands, requests) = watch::channel(Request::default());
    let interrupt = Interrupt::new(Handle::current(), requests, 0);
    // The production decoder owns a plain OS thread, without a Tokio context.
    let decoder = std::thread::spawn(move || {
        assert!(Handle::try_current().is_err());
        let mut reader =
            HttpReader::from_response(interrupt, client, response, Arc::default()).unwrap();
        assert_eq!(reader.seekable_len(), Some(172));
        let mut head = [0; 4];
        reader.read_exact(&mut head).unwrap();
        assert_eq!(&head, b"RIFF");
        assert_eq!(reader.seek(SeekFrom::Current(40)).unwrap(), 44);
        let mut samples = Vec::new();
        reader.read_to_end(&mut samples).unwrap();
        assert_eq!(samples, &wav()[44..]);
        let error = reader.seek(SeekFrom::Start(1)).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    });
    tokio::task::spawn_blocking(move || decoder.join().unwrap())
        .await
        .unwrap();
    tokio::time::timeout(LIMIT, task).await.unwrap().unwrap();
}
