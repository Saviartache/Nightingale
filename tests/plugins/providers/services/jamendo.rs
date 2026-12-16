use super::*;
use crate::plugins::providers::services::tests::provider;

const ROW: &str = r#"<li class="row" data-service="jamendo" data-duration="154">
    <div class="row-title" title="Song">Song &amp; More</div>
    <span class="row-author">Singer</span>
    <a class="row-listen" href="https://www.jamendo.com/track/32">Listen</a></li>"#;

#[tokio::test]
async fn cc_index_resolves_only_jamendo_and_reuses_the_same_window() {
    let p = provider(&SITE);
    let foreign = ROW.replace("www.jamendo.com", "cdn.example.com");
    let other = ROW.replace("data-service=\"jamendo\"", "data-service=\"another\"");
    let body = format!(r#"<form class="searchbar">{foreign}{other}{ROW}{ROW}"#);
    let hits = search::rows(&p, &body).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].id, "jamendo:track/32");
    assert_eq!(hits[0].title, "Song & More");
    assert_eq!(hits[0].artist, "Singer");
    assert_eq!(hits[0].duration_ms, 154_000);
    assert!(search::rows(&p, "Error").is_err());
    let cached = p.results.window("one", 0..10, async { Ok(hits) }).await;
    let next = p
        .results
        .window("one", 1..11, async { unreachable!() })
        .await;
    assert_eq!(cached.unwrap().len(), 1);
    assert!(next.unwrap().is_empty());
    let different = p.results.window("two", 0..10, async { Ok(vec![]) }).await;
    assert!(different.unwrap().is_empty());
}

#[test]
fn jamendo_checks_the_canonical_record_and_storage_track_id() {
    let p = provider(&SITE);
    let body = r#"<meta property="og:url" content="https://www.jamendo.com/track/32/song">
        <meta property="og:type" content="music.song">
        <meta property="og:title" content="Singer - Song | Jamendo">
        <meta property="og:audio:secure_url" content="https://prod-1.storage.jamendo.com/?trackid=32&amp;format=mp31&amp;from=site">"#;
    let read = |s: &str| details(&p, SITE.track("track/32".into()), s);
    assert!(read(body).unwrap().audio.is_some());
    assert!(
        read(&body.replace("trackid=32", "trackid=12"))
            .unwrap()
            .audio
            .is_none()
    );
    assert!(read(&body.replace("track/32", "track/12")).is_none());
}
