use super::*;

#[test]
fn rejects_private_and_mapped_addresses() {
    for address in [
        "0.0.0.0",
        "127.0.0.1",
        "::ffff:127.0.0.1",
        "169.254.169.254",
        "100.64.1.1",
        "192.168.3.2",
        "fe80::1",
        "::1",
        "fc00::1",
    ] {
        assert!(!routable(address.parse().unwrap()), "{address}");
    }
    assert!(routable("1.1.1.1".parse().unwrap()));
    assert!(routable("2606:4700:4700::1111".parse().unwrap()));
}

#[test]
fn tunnel_addresses_are_restricted_to_media_services() {
    let address = "198.18.0.19".parse().unwrap();
    assert!(!routable(address));
    for host in [
        "www.youtube.com",
        "music.youtube.com",
        "i.ytimg.com",
        "rr1.googlevideo.com",
    ] {
        assert_eq!(tunnel_address(host, address), cfg!(feature = "youtube"));
        assert!(!tunnel_address(&format!("{host}.invalid"), address));
    }
    for host in [
        "music.hitmo.net",
        "s1.hitmo.net",
        "p1.hitmo.net",
        "d1.hitmo.net",
    ] {
        assert_eq!(tunnel_address(host, address), cfg!(feature = "hitmo"));
        assert!(!tunnel_address(&format!("{host}.invalid"), address));
        assert!(!tunnel_address(host, "127.0.0.1".parse().unwrap()));
    }
    for host in [
        "ffmpeg.org",
        "ffmpeg.martin-riedl.de",
        "api.github.com",
        "github.com",
        "release-assets.githubusercontent.com",
    ] {
        assert!(!tunnel_address(host, address), "{host}");
    }
    for host in ["easylist.to", "easylist-downloads.adblockplus.org"] {
        assert_eq!(tunnel_address(host, address), cfg!(feature = "adblock"));
    }
    assert!(!tunnel_address(
        "easylist-downloads.adblockplus.org.invalid",
        address
    ));
    assert!(tunnel_address("upload.wikimedia.org", address));
    assert!(!tunnel_address("upload.wikimedia.org.invalid", address));
    assert!(!tunnel_address("example.org", address));
    assert!(!tunnel_address("badgooglevideo.com", address));
    for host in ["zaycev.cdn.zerocdn.com", "zaycev.maroon.zerocdn.com"] {
        assert_eq!(tunnel_address(host, address), cfg!(feature = "zaycev"));
        assert!(!tunnel_address(host, "127.0.0.1".parse().unwrap()));
    }
    for host in [
        "other.cdn.zerocdn.com",
        "zaycev.invalid.cdn.zerocdn.com",
        "zaycev.cdn.zerocdn.com.example.org",
    ] {
        assert!(!tunnel_address(host, address));
    }
    assert!(!tunnel_address(
        "www.youtube.com",
        "127.0.0.1".parse().unwrap()
    ));
}

#[test]
fn catalog_and_artwork_hosts_follow_provider_features() {
    for (host, enabled) in [
        ("api.audius.co", cfg!(feature = "audius")),
        ("creatornode.audius.co", cfg!(feature = "audius")),
        ("archive.org", cfg!(feature = "archive")),
        ("ia903106.us.archive.org", cfg!(feature = "archive")),
        ("api.spotify.com", cfg!(feature = "spotify")),
        ("accounts.spotify.com", cfg!(feature = "spotify")),
        ("open.spotify.com", false),
        ("i.scdn.co", cfg!(feature = "spotify")),
        ("m.soundcloud.com", cfg!(feature = "soundcloud")),
        ("feeds.soundcloud.com", cfg!(feature = "soundcloud")),
        ("cf-media.sndcdn.com", cfg!(feature = "soundcloud")),
        ("api.soundcloud.com", cfg!(feature = "soundcloud")),
        ("secure.soundcloud.com", cfg!(feature = "soundcloud")),
        (
            "playback.media-streaming.soundcloud.cloud",
            cfg!(feature = "soundcloud"),
        ),
        ("i1.sndcdn.com", cfg!(feature = "soundcloud")),
    ] {
        let address = "198.18.0.19".parse().unwrap();
        assert_eq!(tunnel_address(host, address), enabled);
        assert!(!tunnel_address(&format!("{host}.invalid"), address));
        assert!(!tunnel_address(host, "127.0.0.1".parse().unwrap()));
    }
}

#[test]
fn catalog_streams_are_ephemeral_and_bound_to_their_cdn() {
    let hash = "0123456789abcdef0123456789abcdef";
    for raw in [
        format!("https://t4.bcbits.com/stream/{hash}/mp3-128/207?token=x"),
        format!("https://pub0101.101.ru/stream/pro/aac/64/160?token={hash}"),
        format!("https://pub0102.101.ru:8443/stream/pro/aac/64/160?token={hash}"),
        "https://prod-1.storage.jamendo.com/?trackid=5&format=mp31&from=web".into(),
    ] {
        assert_eq!(stream_url(&raw).is_ok(), cfg!(feature = "services"));
        assert!(public_url(&raw).is_err());
    }
    for raw in [
        format!("https://cdnt-preview.dzcdn.net/api/1/1/ac/d1/{hash}.mp3?token=x"),
        format!("https://101.ru:8143/?hash={hash}&date=201906%2F26&start=62"),
        format!("https://pub0101.101.ru/stream/pro/aac/64/160?token={hash}&extra=1"),
        format!("https://pub0101.101.ru/stream/pro/aac/64/160?token={hash}&token={hash}"),
        format!("https://pub0101.101.ru:8443/stream/pro/aac/64/160?token={hash}"),
        format!("https://pub0101.101.ru/stream/pro/aac/64/0?token={hash}"),
        format!("https://pub0101.101.ru/stream/pro/aac/64/non-numeric?token={hash}"),
        format!("https://pub0101.101.ru.invalid/stream/pro/aac/64/160?token={hash}"),
        format!("https://pub0102.101.ru:8443/other/path?token={hash}"),
        format!("https://t4.bcbits.com.invalid/stream/{hash}/mp3-128/207?token=x"),
        format!("https://cdnt-preview.dzcdn.net/api/a/{hash}.exe?token=x"),
        format!("https://101.ru:8144/?hash={hash}&date=201906&start=62"),
        format!("https://101.ru:8143/?hash={hash}&date=201906&start=62&start=0"),
        format!("https://101.ru:8143/?hash={hash}&date=201906&start=62&extra=1"),
        format!("https://101.ru:8143/?hash={hash}&date=2019🍋&start=62"),
        format!("https://101.ru:8143/other?hash={hash}&date=201906&start=62"),
        "https://prod-1.storage.jamendo.com/?trackid=5&format=exe&from=web".into(),
    ] {
        assert!(stream_url(&raw).is_err());
    }
}

#[test]
fn soundcloud_accepts_signed_mp3_only_for_playback() {
    let url = "https://cf-media.sndcdn.com/Xhd5KcWT9AkX.128.mp3?sig=test";
    assert_eq!(stream_url(url).is_ok(), cfg!(feature = "soundcloud"));
    assert!(public_url(url).is_err());
    let original = "https://cf-media.sndcdn.com/UK5Lje6LHm3i?sig=test";
    assert_eq!(stream_url(original).is_ok(), cfg!(feature = "soundcloud"));
    for invalid in [
        "https://cf-media.sndcdn.com.invalid/Xhd5KcWT9AkX.128.mp3?sig=test",
        "https://cf-media.sndcdn.com/a/Xhd5KcWT9AkX.128.mp3?sig=test",
        "https://cf-media.sndcdn.com/Xhd5KcWT9AkX.128.mp3.exe?sig=test",
        "https://i1.sndcdn.com/Xhd5KcWT9AkX.128.mp3?sig=test",
    ] {
        assert!(stream_url(invalid).is_err());
    }
}

#[test]
fn soundcloud_signed_playlists_are_not_persistent_media_links() {
    let root = "https://playback.media-streaming.soundcloud.cloud";
    let url = format!("{root}/track/aac_160k/source/playlist.m3u8?signature=test");
    assert_eq!(stream_url(&url).is_ok(), cfg!(feature = "soundcloud"));
    assert!(public_url(&url).is_err());
    for path in ["init.mp4", "data000.m4s", "track.mp3", "x%2Fy.m3u8"] {
        assert!(stream_url(&format!("{root}/track/{path}?signature=test")).is_err());
    }
}

#[test]
fn signed_stream_exceptions_follow_enabled_plugins() {
    let signed = "https://rr1.googlevideo.com/videoplayback?x=1";
    assert_eq!(stream_url(signed).is_ok(), cfg!(feature = "youtube"));
    assert!(public_url(signed).is_err());
    for url in [
        "https://rr1.googlevideo.com/audio?x=1",
        "https://rr1.googlevideo.com.invalid/videoplayback?x=1",
        "https://badgooglevideo.com/videoplayback?x=1",
        "https://rr1.googlevideo.com:8443/videoplayback?x=1",
        "https://name@rr1.googlevideo.com/videoplayback?x=1",
    ] {
        assert!(stream_url(url).is_err());
    }
}
