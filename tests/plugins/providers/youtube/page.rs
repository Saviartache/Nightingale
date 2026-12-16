use super::receive;
use crate::network::gzip::tests::{compressed, request};

async fn page(encoding: &str, data: &[u8]) -> Result<String, String> {
    request(encoding, data, async |client, url| {
        receive(client.get(url)).await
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
