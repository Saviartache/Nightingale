use super::*;
use crate::plugins::providers::services::{tests::provider, tidal};

fn track(html: &str) -> Option<Track> {
    let provider = provider(&tidal::SITE);
    parse(&provider, provider.site.track("track/42".into()), html)
}

#[test]
fn recording_checks_the_exact_song_and_keeps_public_metadata() {
    let html = r#"<script type="application/ld+json">
        {"@type":["MusicRecording"],"url":"https://tidal.com/track/42",
         "byArtist":[{"name":"Sun"},{"name":"Sky"}],"name":"Cloud &#x26; Rain",
         "inAlbum":{"name":"Spring"},"duration":"PT1H2M3S",
         "image":"https://resources.tidal.com/images/art.jpg?private=1"}
        </script>"#;
    let song = track(html).unwrap();
    assert_eq!(song.title, "Cloud & Rain");
    assert_eq!(song.artist, "Sun, Sky");
    assert_eq!(song.album, "Spring");
    assert_eq!(song.duration_ms, 3_723_000);
    assert_eq!(
        song.artwork.as_deref(),
        Some("https://resources.tidal.com/images/art.jpg")
    );
    for bad in ["https://tidal.com/track/7", "invalid", "https://x.org/42"] {
        assert!(track(&html.replace("https://tidal.com/track/42", bad)).is_none());
    }
}

#[test]
fn a_site_error_page_cannot_become_a_track() {
    let html = r#"<meta property="og:url" content="https://tidal.com/track/42">
        <meta name="og:title" content="A &amp; B">
        <meta name="music:duration" content="123">"#;
    assert!(track(html).is_none());
    let html = format!("{html}<meta property='og:type' content='music.song'>");
    let song = track(&html).unwrap();
    assert_eq!(song.title, "A & B");
    assert_eq!(song.duration_ms, 123000);
    assert!(track(&html.replace("music.song", "website")).is_none());
}

#[test]
fn durations_and_entities_are_bounded_and_decoded_once() {
    for raw in ["PT", "PT-2S", "PT25H", "P1D", "PT18446744073709551615H"] {
        assert_eq!(duration(raw), None);
    }
    assert_eq!(decode("a &amp;lt; &#39; b & c"), "a &lt; ' b & c");
    assert!(label("a\nb").is_none());
    assert!(label(&"a".repeat(2049)).is_none());
}
