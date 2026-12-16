use super::*;
use flate2::{Compression, write::GzEncoder};
use reqwest::Client;
use std::io::Write;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

pub(crate) fn compressed(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(bytes).unwrap();
    encoder.finish().unwrap()
}

pub(crate) async fn request(
    encoding: &str,
    data: &[u8],
    get: impl AsyncFnOnce(Client, String) -> Result<String, String>,
) -> Result<String, String> {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/document", listener.local_addr().unwrap());
    let client = Client::builder().no_proxy().build().unwrap();
    let serve = async {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut buffer = [0; 1024];
        let mut read = 0;
        while !buffer[..read].ends_with(b"\r\n\r\n") {
            let count = stream.read(&mut buffer[read..]).await.unwrap();
            assert_ne!(count, 0);
            read += count;
        }
        let request = std::str::from_utf8(&buffer[..read]).unwrap();
        assert!(
            request
                .lines()
                .any(|line| line.eq_ignore_ascii_case("accept-encoding: gzip"))
        );
        let mut headers = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n", data.len());
        if !encoding.is_empty() {
            headers.push_str(&format!("Content-Encoding: {encoding}\r\n"));
        }
        headers.push_str("Connection: close\r\n\r\n");
        let mut response = headers.into_bytes();
        response.extend_from_slice(data);
        stream.write_all(&response).await.unwrap();
    };
    let work = async { tokio::join!(serve, get(client, url)).1 };
    tokio::time::timeout(Duration::from_secs(5), work)
        .await
        .unwrap()
}

#[test]
fn accepts_only_single_supported_encodings() {
    let mut headers = HeaderMap::new();
    assert!(!encoded(&headers).unwrap());
    headers.insert(CONTENT_ENCODING, "identity".parse().unwrap());
    assert!(!encoded(&headers).unwrap());
    headers.insert(CONTENT_ENCODING, "GZip".parse().unwrap());
    assert!(encoded(&headers).unwrap());
    headers.append(CONTENT_ENCODING, "gzip".parse().unwrap());
    assert!(encoded(&headers).is_err());
    headers.insert(CONTENT_ENCODING, "gzip, br".parse().unwrap());
    assert!(encoded(&headers).is_err());
}

#[test]
fn limits_both_wire_size_and_combined_size_of_all_members() {
    let mut data = compressed(&[42; 4096]);
    assert_eq!(decode(data.clone(), 4096).unwrap(), [42; 4096]);
    data.extend(compressed(&[42]));
    assert_eq!(decode(data, 4096).unwrap_err(), TOO_LARGE);
    assert_eq!(decode(compressed(b"x"), 1).unwrap_err(), TOO_LARGE);
}

#[test]
fn rejects_truncated_trailing_and_corrupt_data_even_at_the_limit() {
    let mut data = compressed(&[42; 4096]);
    data.push(0);
    assert_eq!(decode(data.clone(), 4096).unwrap_err(), INVALID);
    data.truncate(data.len() - 2);
    assert_eq!(decode(data, 4096).unwrap_err(), INVALID);
    let mut corrupt = compressed(&[42; 4096]);
    let checksum = corrupt.len() - 8;
    corrupt[checksum] ^= 1;
    assert_eq!(decode(corrupt, 4096).unwrap_err(), INVALID);
}
