mod recovery;
mod retry;
mod temporary;

use super::Download;
use crate::core::Track;
use crate::network::public_url;

#[test]
fn persistent_links_cannot_include_credentials_or_local_destinations() {
    for link in [
        "http://example.org/song.mp3",
        "https://127.1/song.mp3",
        "https://[::1]/song.mp3",
        "https://internal.local/song.mp3",
        "https://localhost./song.mp3",
        "https://name:password@example.org/song.mp3",
        "https://example.org/song.mp3?token=private",
        "https://example.org/song.mp3#private",
        "https://example.org:9000/song.mp3",
    ] {
        assert!(public_url(link).is_err());
        assert!(Download::direct(link).is_err());
    }
}

#[test]
fn direct_sources_keep_original_quality_and_a_stable_identity() {
    let first = Download::direct("https://MUSIC.example.org/mix.FLAC").unwrap();
    let second = Download::direct("https://music.example.org/mix.FLAC").unwrap();
    assert_eq!(first.track, second.track);
    assert_eq!(first.track.format, "flac");
    assert_eq!(first.track.source_id, "https://music.example.org/mix.FLAC");
    assert_eq!(first.track.provider, "direct");
    assert!(Download::direct("https://music.example.org/poster.jpg").is_err());

    let track = Track {
        format: "mp3".into(),
        quality: "320 kb/s".into(),
        provider: "catalog".into(),
        source_id: "423".into(),
        id: "catalog:423".into(),
        title: "Test".into(),
        ..Track::default()
    };
    let spec = Download::new(track.clone(), "https://music.example.org/423").unwrap();
    assert_eq!(spec.track, track);
    assert!(spec.with_sha256("invalid").is_err());
}
