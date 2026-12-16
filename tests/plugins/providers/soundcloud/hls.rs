use super::*;
use crate::core::fmp4;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

const BASE: &str = "https://playback.media-streaming.soundcloud.cloud/293/aac_160k/track/";
const VOD: &str = r#"#EXTM3U
#EXT-X-VERSION:7
#EXT-X-TARGETDURATION:6
#EXT-X-PLAYLIST-TYPE:VOD
#EXT-X-MAP:URI="init.mp4?signature=init"
#EXTINF:5.1235,
seg0.m4s?signature=first
#EXTINF:5.1235,
seg1.m4s
#EXTINF:0.420,
seg2.m4s
#EXT-X-ENDLIST
"#;

fn playlist() -> Url {
    Url::parse(&format!("{BASE}playlist.m3u8?signature=playlist")).unwrap()
}

fn parse(text: &str) -> Result<Stream, String> {
    let url = playlist();
    let manifest = Manifest::parse(&url, text, 10_660)?;
    Ok(Stream::new(Client::new(), url, manifest))
}

#[test]
fn timeline_includes_init_and_seeks_to_the_right_media_fragment() {
    let source = parse(&VOD.replace("seg0.m4s", &format!("{BASE}seg0.m4s"))).unwrap();
    assert_eq!(source.provider(), "soundcloud");
    assert_eq!(source.url(), playlist().as_str());
    assert_eq!(source.fragment_count(), 4);
    assert_eq!(source.duration_ms(), 10_667);
    assert_eq!(source.fragment_at(0), (1, 0));
    assert_eq!(source.fragment_at(5_122), (1, 0));
    assert_eq!(source.fragment_at(10_246), (2, 5_123));
    assert_eq!(source.fragment_at(10_247), (3, 10_247));
    assert_eq!(source.fragment_at(u64::MAX), (3, 10_247));
    let manifest = &source.manifest;
    assert_eq!(manifest.url(0).unwrap().query(), Some("signature=init"));
    assert_eq!(manifest.url(1).unwrap().query(), Some("signature=first"));
    assert_eq!(manifest.url(2).unwrap().query(), None);
    assert!(manifest.url(4).is_none());
}

#[test]
fn rejects_truncated_encrypted_unbounded_and_non_vod_playlists() {
    for (from, to) in [
        ("#EXTM3U", "bad"),
        ("#EXT-X-ENDLIST", ""),
        ("#EXT-X-ENDLIST", "#EXTINF:1,\n#EXT-X-ENDLIST"),
        ("#EXT-X-ENDLIST", "#EXT-X-ENDLIST\nseg3.m4s"),
        ("#EXT-X-PLAYLIST-TYPE:VOD", "#EXT-X-PLAYLIST-TYPE:EVENT"),
        ("#EXT-X-VERSION:7", "#EXT-X-KEY:METHOD=AES-128,URI=\"key\""),
        ("#EXT-X-VERSION:7", "#EXT-X-DISCONTINUITY"),
        ("#EXT-X-VERSION:7", "#EXT-X-BYTERANGE:123@456"),
        ("#EXT-X-MAP", "#comment"),
        ("5.1235", "NaN"),
        ("5.1235", "0"),
        ("5.1235", "-1"),
        ("5.1235", "1e10"),
        ("0.420", "20000"),
        ("seg1.m4s", "seg1.ts"),
        ("seg1.m4s", "seg0.m4s?signature=first"),
        ("#EXTINF:0.420,", ""),
    ] {
        assert!(parse(&VOD.replace(from, to)).is_err(), "{to}");
    }
    assert!(Manifest::parse(&playlist(), VOD, 200_000).is_err());
}

#[test]
fn no_cross_track_or_cross_origin_fragment_requests() {
    for raw in [
        "https://example.com/seg1.m4s".to_owned(),
        format!("{}seg1.m4s", BASE.replace("293", "294")),
        format!("{}seg1.m4s", BASE.replace("https:", "http:")),
        format!("{}seg1.m4s", BASE.replace("https://", "https://user@")),
        format!("{}seg1.m4s", BASE.replace(".cloud/", ".cloud:8443/")),
        "../another/seg1.m4s".to_owned(),
        "seg1.m4s#fragment".to_owned(),
        "seg1.m4s?key=secret\tvalue".to_owned(),
        format!("seg1.m4s?key={}", "x".repeat(8192)),
    ] {
        let err = parse(&VOD.replace("seg1.m4s", &raw)).err().unwrap();
        assert!(!err.contains("secret"));
        assert!(!err.contains(&raw));
    }
    assert!(parse(&VOD.replace("init.mp4", "https://example.com/init.mp4")).is_err());
}

#[tokio::test]
async fn refuses_forged_manifest_urls_and_out_of_range_requests_before_io() {
    let client = Client::new();
    for url in [
        "https://example.org/playlist.m3u8".to_owned(),
        format!("{BASE}init.mp4"),
        format!("{BASE}playlist.m3u8?signature=private#fragment"),
    ] {
        let result = source(&client, Url::parse(&url).unwrap(), 10_660).await;
        assert!(result.is_err());
    }
    let stream = parse(VOD).unwrap();
    assert!(stream.fragment(usize::MAX).await.is_err());
    let mut recording = Vec::new();
    for (index, fragment) in [fmp4::initialization(), fmp4::fragment(1)]
        .into_iter()
        .enumerate()
    {
        assert!(valid_mp4(&fragment, index == 0));
        let bytes: Arc<[u8]> = fragment.into();
        stream.prefix[index].set(bytes.clone()).unwrap();
        let cached = stream.fragment(index).await.unwrap();
        assert!(Arc::ptr_eq(&bytes, &cached));
        let preview = stream.buffered_fragment(index).await.unwrap();
        assert!(Arc::ptr_eq(&bytes, &preview));
        recording.extend_from_slice(&cached);
    }
    let decoder = rodio::Decoder::builder()
        .with_data(std::io::Cursor::new(recording))
        .with_seekable(false)
        .build()
        .unwrap();
    assert_eq!(decoder.count(), 2048);
}

#[tokio::test]
async fn preview_waits_for_playback_and_never_owns_the_previous_media_parts() {
    use futures::{FutureExt, poll};

    let stream = parse(VOD).unwrap();
    assert!(stream.buffered_fragment(0).await.is_none());
    assert!(stream.buffered_fragment(1).await.is_none());
    assert!(stream.buffered_fragment(4).await.is_none());
    let mut next = stream.buffered_fragment(2);
    assert!(poll!(&mut next).is_pending());
    let second: Arc<[u8]> = fmp4::fragment(2).into();
    let third: Arc<[u8]> = fmp4::fragment(3).into();
    stream.publish(2, &second);
    stream.publish(3, &third);
    let bytes = next.now_or_never().unwrap().unwrap();
    assert!(Arc::ptr_eq(&bytes, &second));
    drop(bytes);
    assert_eq!(Arc::strong_count(&second), 1);
    drop(second);
    assert!(stream.buffered_fragment(2).await.is_none());
    assert!(Arc::ptr_eq(
        &stream.buffered_fragment(3).await.unwrap(),
        &third
    ));
}

#[test]
fn fragment_boxes_must_be_complete_and_in_the_right_order() {
    let init = b"\0\0\0\x0cftypiso6\0\0\0\x0cmoovdata";
    let media = b"\0\0\0\x0cstypiso6\0\0\0\x0cmoofdata\0\0\0\x0cmdatdata";
    assert!(valid_mp4(init, true));
    assert!(valid_mp4(media, false));
    assert!(!valid_mp4(media, true));
    assert!(!valid_mp4(init, false));
    assert!(!valid_mp4(&media[..media.len() - 1], false));
    assert!(!valid_mp4(&media[..24], false));
    assert!(!valid_mp4(b"\0\0\0\x01moof", false));
    assert!(!valid_mp4(b"\0\0\0\0moof", false));
    assert!(!valid_mp4(b"<html>not an audio stream</html>", false));
}

async fn request(reply: &'static [u8]) -> Result<Vec<u8>, String> {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = Url::parse(&format!(
        "http://{}/seg0.m4s",
        listener.local_addr().unwrap()
    ))
    .unwrap();
    let server = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut bytes = vec![];
        while !bytes.ends_with(b"\r\n\r\n") {
            bytes.push(socket.read_u8().await.unwrap());
            assert!(bytes.len() < 4096);
        }
        socket.write_all(reply).await.unwrap();
        String::from_utf8(bytes).unwrap().to_lowercase()
    });
    let client = Client::builder().no_proxy().build().unwrap();
    let response = fetch(&client, &url, 4).await;
    let headers = server.await.unwrap();
    assert!(headers.starts_with("get /seg0.m4s "));
    assert!(headers.contains("accept-encoding: identity\r\n"));
    assert!(!headers.contains("authorization:"));
    response
}

#[tokio::test]
async fn enforces_response_limit_even_without_content_length() {
    let valid = b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\n1234";
    assert_eq!(request(valid).await.unwrap(), b"1234");
    for response in [
        &b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\n12345"[..],
        b"HTTP/1.1 200 OK\r\n\r\n12345",
        b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\n123",
        b"HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\n\r\n123",
        b"HTTP/1.1 206 Partial Content\r\n\r\n123",
        b"HTTP/1.1 403 Forbidden\r\n\r\nsecret",
    ] {
        let err = request(response).await.unwrap_err();
        assert!(!err.contains("secret") && !err.contains("http://"));
    }
}
