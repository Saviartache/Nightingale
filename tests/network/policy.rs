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
        ("open.spotify.com", cfg!(feature = "spotify")),
        ("i.scdn.co", cfg!(feature = "spotify")),
        ("m.soundcloud.com", cfg!(feature = "soundcloud")),
        ("i1.sndcdn.com", cfg!(feature = "soundcloud")),
    ] {
        let address = "198.18.0.19".parse().unwrap();
        assert_eq!(tunnel_address(host, address), enabled);
        assert!(!tunnel_address(&format!("{host}.invalid"), address));
        assert!(!tunnel_address(host, "127.0.0.1".parse().unwrap()));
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
