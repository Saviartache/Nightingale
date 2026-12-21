use super::receive;
use crate::network::gzip::tests::{compressed, request};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

async fn page(encoding: &str, data: &[u8]) -> Result<String, String> {
    request(encoding, data, async |client, url| {
        receive(client.get(url), &[]).await
    })
    .await
}

#[tokio::test]
async fn accepts_compressed_and_plain_pages() {
    let html = "<script>ytInitialPlayerResponse = {}</script>";
    for header in ["", "identity"] {
        assert_eq!(page(header, html.as_bytes()).await.unwrap(), html);
    }
    let data = compressed(html.as_bytes());
    assert_eq!(page("GZip", &data).await.unwrap(), html);
}

#[tokio::test]
async fn refuses_invalid_compressed_pages() {
    assert!(page("gzip", b"not compressed").await.is_err());
    assert!(page("br", b"test").await.is_err());
    assert!(page("gzip, gzip", &compressed(b"test")).await.is_err());
}

const CHALLENGE: &str = "302 Found\r\nLocation: https://www.google.com/sorry/index";
const CONSENT: &str = "302 Found\r\nLocation: https://consent.youtube.com/m";

// Serves the given status lines in order and reports how many requests arrived.
async fn redirected(statuses: &[&str]) -> (Result<String, String>, usize) {
    let socket = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();
    let url = format!("http://{}/watch", socket.local_addr().unwrap());
    let mut served = 0;
    let serve = async {
        for status in statuses {
            let (mut stream, _) = socket.accept().await.unwrap();
            let mut input = [0; 1024];
            assert_ne!(stream.read(&mut input).await.unwrap(), 0);
            let body = if status.starts_with("200") {
                "page"
            } else {
                ""
            };
            let reply = format!(
                "HTTP/1.1 {status}\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            );
            served += 1;
            stream.write_all(reply.as_bytes()).await.unwrap();
        }
        std::future::pending::<()>().await
    };
    let delays = [Duration::from_millis(1); 3];
    let result = tokio::select! {
        result = receive(client.get(url), &delays) => result,
        _ = serve => unreachable!(),
        _ = tokio::time::sleep(Duration::from_secs(5)) => panic!("request timed out"),
    };
    (result, served)
}

#[tokio::test]
async fn retries_a_found_page_up_to_three_times() {
    let (page, served) = redirected(&[CHALLENGE, CHALLENGE, CHALLENGE, "200 OK"]).await;
    assert_eq!((page.unwrap().as_str(), served), ("page", 4));

    let (page, served) = redirected(&[CHALLENGE; 5]).await;
    assert!(page.unwrap_err().contains("HTTP 302"));
    assert_eq!(served, 4);
}

#[tokio::test]
async fn does_not_retry_consent_or_other_failures() {
    let (page, served) = redirected(&[CONSENT, "200 OK"]).await;
    assert!(page.unwrap_err().contains("согласия"));
    assert_eq!(served, 1);

    let (page, served) = redirected(&["404 Not Found", "200 OK"]).await;
    assert!(page.unwrap_err().contains("HTTP 404"));
    assert_eq!(served, 1);
}
