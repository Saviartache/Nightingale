use super::*;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::mpsc;

#[test]
fn local_cover_has_priority_and_cannot_escape_the_artwork_directory() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("store");
    let services = Services::new(root.clone(), mpsc::channel(16).0).unwrap();
    let mut track = Track {
        provider: "youtube".into(),
        source_id: "abcdefghijk".into(),
        artwork: Some("artwork/cover.png".into()),
        ..Track::default()
    };
    let expected = root.join("artwork/cover.png");
    assert_eq!(reference(&services, &track).as_deref(), expected.to_str());
    for path in ["artwork/../config.json", "artwork/a/b", "artwork/a\nb"] {
        track.artwork = Some(path.into());
        assert!(reference(&services, &track).is_none());
    }
}

#[test]
fn generated_covers_precede_metadata_and_references_are_provider_scoped() {
    let temp = tempfile::tempdir().unwrap();
    let services = Services::new(temp.path().join("store"), mpsc::channel(16).0).unwrap();
    let mut track = Track {
        provider: "youtube".into(),
        source_id: "abcdefghijk".into(),
        artwork: Some("https://i.ytimg.com/other.jpg?private=value".into()),
        ..Track::default()
    };
    assert_eq!(
        reference(&services, &track).as_deref(),
        Some("youtube\nhttps://i.ytimg.com/vi/abcdefghijk/hqdefault.jpg")
    );
    track.provider = "hitmo".into();
    track.artwork = Some("https://s1.hitmo.net/cover.jpg".into());
    assert_eq!(
        reference(&services, &track).as_deref(),
        Some("hitmo\nhttps://s1.hitmo.net/cover.jpg")
    );
    track.provider = "direct".into();
    assert!(reference(&services, &track).is_none());
}

#[tokio::test]
async fn both_sides_of_the_bridge_reject_untrusted_or_private_addresses() {
    let temp = tempfile::tempdir().unwrap();
    let services = Services::new(temp.path().join("store"), mpsc::channel(16).0).unwrap();
    for raw in [
        "http://i.ytimg.com/a.jpg",
        "https://i.ytimg.com.example.org/a.jpg",
        "https://user:pass@i.ytimg.com/a.jpg",
        "https://i.ytimg.com/a.jpg?token=private",
        "https://i.ytimg.com/a.jpg#private",
        "https://i.ytimg.com/a.jpg\nmore",
        "file:///artwork/picture.png",
    ] {
        let track = Track {
            provider: "youtube".into(),
            artwork: Some(raw.into()),
            ..Track::default()
        };
        assert!(reference(&services, &track).is_none());
        assert!(fetch(&services, &track.provider, raw).await.is_none());
    }
}

async fn receive(headers: &str, body: &[u8]) -> Option<Vec<u8>> {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/image", listener.local_addr().unwrap());
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();
    let server = async {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut request = Vec::new();
        while !request.ends_with(b"\r\n\r\n") {
            request.push(socket.read_u8().await.unwrap());
            assert!(request.len() < 4096);
        }
        let response = format!("HTTP/1.1 {headers}\r\nConnection: close\r\n\r\n");
        socket.write_all(response.as_bytes()).await.unwrap();
        socket.write_all(body).await.unwrap();
    };
    let load = async { read(client.get(url).send().await.unwrap()).await };
    tokio::join!(server, load).1
}

#[tokio::test]
async fn accepts_an_image_but_rejects_redirects_non_images_and_oversize_responses() {
    let image = b"\x89PNG\r\n\x1a\n";
    assert_eq!(receive("200 OK", image).await.as_deref(), Some(&image[..]));
    let redirect = "302 Found\r\nLocation: https://example.net";
    assert!(receive(redirect, image).await.is_none());
    assert!(receive("200 OK", b"<html>").await.is_none());
    let oversized = format!("200 OK\r\nContent-Length: {}", MAX_BYTES + 1);
    assert!(receive(&oversized, image).await.is_none());
    let mut body = vec![0; MAX_BYTES + 1];
    body[..image.len()].copy_from_slice(image);
    assert!(receive("200 OK", &body).await.is_none());
    assert_eq!(
        receive("200 OK", &body[..MAX_BYTES]).await.unwrap().len(),
        MAX_BYTES
    );
}
