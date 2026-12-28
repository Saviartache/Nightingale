use super::*;
use crate::core::engine::request::Request;
use crate::network::RequestFilter;
use std::io::{self, Read, Seek, SeekFrom};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::runtime::Handle;
use tokio::sync::watch;

#[path = "http/retry.rs"]
mod retry;

const LIMIT: Duration = Duration::from_secs(5);

fn data() -> Vec<u8> {
    let mut bytes = b"RIFF".to_vec();
    bytes.extend(4..172);
    bytes
}

fn reader(interrupt: Interrupt, client: Client, response: Response) -> HttpReader {
    let slot = Cache::default().slot("test", response.url().clone());
    let stream = Staged {
        response,
        pending: Vec::new(),
    };
    HttpReader::from_response(interrupt, client, slot, stream, Arc::default()).unwrap()
}

#[test]
fn malformed_tags_are_not_valid_resume_tokens() {
    assert!(network::strong_etag("\"valid-1\""));
    for tag in ["", "a", "\"", "W/\"weak\"", "\"invalid token\"", "\"a\"b\""] {
        assert!(!network::strong_etag(tag));
    }
}

async fn clip_response(response: &'static [u8]) -> (Client, Response) {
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
        socket.write_all(response).await.unwrap();
    });
    let response = client.get(url).send().await.unwrap();
    task.await.unwrap();
    (client, response)
}

const CLIP: &[u8] = b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\nConnection: close\r\n\r\nRIFF";

#[tokio::test]
async fn initial_206_must_cover_the_complete_recording() {
    let (_, full) = clip_response(
        b"HTTP/1.1 206 Partial Content\r\nContent-Length: 4\r\nContent-Range: bytes 0-3/4\r\n\r\nRIFF",
    ).await;
    assert_eq!(Meta::read(&full).unwrap().length, Some(4));
    let (_, short) = clip_response(
        b"HTTP/1.1 206 Partial Content\r\nContent-Length: 4\r\nContent-Range: bytes 0-3/5\r\n\r\nRIFF",
    ).await;
    assert!(Meta::read(&short).is_err());
}

#[tokio::test]
async fn short_audio_without_ranges_is_seekable_without_a_second_request() {
    let (client, response) = clip_response(CLIP).await;
    let (_commands, requests) = watch::channel(Request::default());
    let interrupt = Interrupt::new(Handle::current(), requests, 0);
    tokio::task::spawn_blocking(move || {
        let mut reader = reader(interrupt, client, response);
        assert_eq!(reader.seekable_len(), None);
        let mut clip = reader.small_clip().unwrap().unwrap();
        clip.seek(SeekFrom::End(-2)).unwrap();
        let mut bytes = [0; 2];
        Read::read_exact(&mut clip, &mut bytes).unwrap();
        assert_eq!(bytes, *b"FF");
    })
    .await
    .unwrap();
}

struct Reject;

impl RequestFilter for Reject {
    fn blocked(&self, provider: &str, _: &str, _: &str, kind: &str) -> bool {
        provider == "test" && kind == "media"
    }
}

#[tokio::test]
async fn applying_a_filter_vetoes_a_previously_cached_track() {
    let (client, response) = clip_response(CLIP).await;
    let meta = Meta::read(&response).unwrap();
    let remote = Remote::new(client, Filters::default().with(Reject));
    let target = "https://example.net/clip";
    let slot = remote.cache.slot("test", stream_url(target).unwrap());
    slot.save(Clip {
        meta,
        bytes: Arc::new(b"RIFF".to_vec()),
    });
    remote.filters.set_enabled("test", false);
    remote.prefetch("test", target, false).await.unwrap();
    remote.filters.set_enabled("test", true);
    assert!(remote.prefetch("test", target, false).await.is_err());
    let (_commands, requests) = watch::channel(Request::default());
    let interrupt = Interrupt::new(Handle::current(), requests, 0);
    tokio::task::spawn_blocking(move || {
        assert!(
            remote
                .open(
                    interrupt,
                    "test",
                    target,
                    &Session::default(),
                    Arc::default()
                )
                .is_err()
        );
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn a_changed_representation_cannot_be_spliced_onto_a_cached_prefix() {
    let (_, initial) =
        clip_response(b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\nETag: \"old\"\r\n\r\nRIFF").await;
    let meta = Meta::read(&initial).unwrap();
    let (_, changed) = clip_response(
        b"HTTP/1.1 206 Partial Content\r\nContent-Length: 2\r\nContent-Range: bytes 2-3/4\r\nETag: \"new\"\r\n\r\nAB",
    )
    .await;
    assert!(!meta.valid_range(&changed, 2, 4));
}

#[tokio::test]
async fn non_storable_audio_is_not_added_to_history() {
    let (_, response) = clip_response(
        b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\nCache-Control: private, no-store\r\n\r\nRIFF",
    )
    .await;
    assert!(Meta::read(&response).unwrap().target().is_none());
}

const MODIFIED: &str = "Wed, 21 Oct 2015 07:28:00 GMT";

#[tokio::test]
async fn interrupted_uncached_playback_resumes_once_at_the_exact_offset() {
    for (tag, tail) in [("same", "wave"), ("other", "wave"), ("same", "w")] {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/audio", listener.local_addr().unwrap());
        let client = Client::builder().no_proxy().timeout(LIMIT).build().unwrap();
        let task = tokio::spawn(async move {
            for retry in [false, true] {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut headers = Vec::new();
                while !headers.ends_with(b"\r\n\r\n") {
                    headers.push(socket.read_u8().await.unwrap());
                    assert!(headers.len() < 4096);
                }
                let reply = if retry {
                    let request = String::from_utf8(headers).unwrap().to_lowercase();
                    assert!(request.contains("range: bytes=4-\r\n"));
                    assert!(request.contains("if-range: \"same\"\r\n"));
                    format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 4-7/8\r\n\
                         Content-Length: 4\r\nETag: \"{tag}\"\r\nConnection: close\r\n\r\n{tail}"
                    )
                } else {
                    "HTTP/1.1 200 OK\r\nContent-Length: 8\r\nETag: \"same\"\r\n\
                     Accept-Ranges: bytes\r\nCache-Control: no-store\r\nConnection: close\r\n\r\nRIFF".into()
                };
                socket.write_all(reply.as_bytes()).await.unwrap();
            }
        });
        let response = client.get(url).send().await.unwrap();
        let (_commands, requests) = watch::channel(Request::default());
        let interrupt = Interrupt::new(Handle::current(), requests, 0);
        tokio::task::spawn_blocking(move || {
            let mut reader = reader(interrupt, client, response);
            let mut audio = Vec::new();
            let result = reader.read_to_end(&mut audio);
            if tag != "same" {
                assert_eq!(result.unwrap_err().kind(), io::ErrorKind::InvalidData);
                assert_eq!(audio, b"RIFF");
            } else if tail.len() == 4 {
                assert_eq!(result.unwrap(), 8);
                assert_eq!(audio, b"RIFFwave");
            } else {
                assert!(result.is_err());
                assert_eq!(audio, b"RIFFw");
            }
        })
        .await
        .unwrap();
        tokio::time::timeout(LIMIT, task).await.unwrap().unwrap();
    }
}

async fn server(listener: TcpListener, tag: &str, expected: &str) {
    let data = data();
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
        let mut reader = reader(interrupt, client, response);
        assert_eq!(reader.seekable_len(), Some(172));
        let mut head = [0; 4];
        reader.read_exact(&mut head).unwrap();
        assert_eq!(&head, b"RIFF");
        assert_eq!(reader.seek(SeekFrom::Current(40)).unwrap(), 44);
        let mut samples = Vec::new();
        reader.read_to_end(&mut samples).unwrap();
        assert_eq!(samples, &data()[44..]);
        let error = reader.seek(SeekFrom::Start(1)).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    });
    tokio::task::spawn_blocking(move || decoder.join().unwrap())
        .await
        .unwrap();
    tokio::time::timeout(LIMIT, task).await.unwrap().unwrap();
}
