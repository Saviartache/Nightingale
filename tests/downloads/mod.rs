mod recovery;
mod temporary;

use super::Download;
use crate::content_blocker::{ContentBlocker, public_url};
use crate::core::Track;
use crate::storage::Storage;
use reqwest::dns::{Name, Resolve, Resolving};

struct Offline;

impl Resolve for Offline {
    fn resolve(&self, _: Name) -> Resolving {
        Box::pin(async { Err("offline".into()) })
    }
}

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

#[tokio::test]
async fn cached_rules_filter_offline_and_respect_per_provider_policy() {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().to_owned()).unwrap();
    let header = format!("[Adblock Plus 2.0]\n! {}\n", "x".repeat(1024));
    std::fs::write(
        storage.resolve("filters/easylist.txt").unwrap(),
        format!("{header}audio.example##.advert\n##.sponsored\n"),
    )
    .unwrap();
    std::fs::write(
        storage.resolve("filters/easyprivacy.txt").unwrap(),
        format!("{header}||tracker.example^\n"),
    )
    .unwrap();
    let client = reqwest::Client::builder()
        .no_proxy()
        .dns_resolver(Offline)
        .build()
        .unwrap();
    let engine = ContentBlocker::new(storage, client);
    engine.refresh().await.unwrap();
    let page = "https://audio.example/";
    let tracker = "https://tracker.example/play.mp3";
    assert!(engine.blocked("a", tracker, page, "media"));
    assert!(!engine.blocked("a", page, page, "media"));
    assert_eq!(engine.selectors("a", page), [".advert"]);
    assert_eq!(
        engine.dom_selectors("a", page, &["sponsored"], &[]),
        [".advert", ".sponsored"]
    );
    engine.set_enabled("a", false);
    assert!(!engine.blocked("a", tracker, page, "media"));
    assert!(engine.selectors("a", page).is_empty());
    assert!(engine.blocked("b", tracker, page, "media"));
    assert!(engine.force_refresh().await.is_err());
    assert!(engine.blocked("b", tracker, page, "media"));
}
