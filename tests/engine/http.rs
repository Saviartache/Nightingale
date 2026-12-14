use super::*;
use crate::{engine::native::Request, library::tests::wav};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::runtime::Handle;
use tokio::sync::watch;

const LIMIT: Duration = Duration::from_secs(5);

async fn server(listener: TcpListener) {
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
            assert!(headers.contains("if-range: \"test\"\r\n"));
            format!("206 Partial Content\r\nContent-Range: bytes {start}-171/172")
        };
        let header = format!(
            "HTTP/1.1 {status}\r\nAccept-Ranges: bytes\r\nContent-Length: {}\r\n\
             ETag: \"test\"\r\nConnection: close\r\n\r\n",
            data.len() - offset
        );
        socket.write_all(header.as_bytes()).await.unwrap();
        socket.write_all(&data[offset..]).await.unwrap();
    }
}

#[tokio::test]
async fn seek_preserves_bytes_and_checks_response_range() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/audio", listener.local_addr().unwrap());
    let client = Client::builder().no_proxy().timeout(LIMIT).build().unwrap();
    let task = tokio::spawn(server(listener));
    let response = client.get(url).send().await.unwrap();
    let (_commands, requests) = watch::channel(Request::default());
    let interrupt = Interrupt::new(Handle::current(), requests, 0);
    tokio::task::spawn_blocking(move || {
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
    })
    .await
    .unwrap();
    tokio::time::timeout(LIMIT, task).await.unwrap().unwrap();
}
