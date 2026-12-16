use crate::catalog::browser::Browser;
use crate::catalog::query::{self, Batch, Page};
use crate::{Selection, Services, track};
use futures::StreamExt;
use serde_json::Value;
use tokio::sync::mpsc;

#[tokio::test]
async fn only_enabled_native_services_are_included_in_playback() {
    let temp = tempfile::tempdir().unwrap();
    let (events, _receiver) = mpsc::channel(20);
    let s = Services::new(temp.path().join("store"), events).unwrap();
    let link = |raw| s.providers.track_link(raw).unwrap();
    let song = link("https://soundcloud.com/forss/flickermood");
    let external = nightingale::core::Track {
        provider: "removed".into(),
        id: "removed:track/123".into(),
        source_id: "track/123".into(),
        ..Default::default()
    };
    let info = track(&s, &song);
    assert_eq!(info["service"]["name"], "SoundCloud");
    assert!(info["service"].get("url").is_none());
    assert!(query::providers(&s).all(|p| p.capabilities().playback));
    assert_eq!(
        query::providers(&s).map(|p| p.id()).collect::<Vec<_>>(),
        ["hitmo", "soundcloud", "youtube", "zaycev"]
    );
    let mut browser = Browser::default();
    let batch = Batch {
        tracks: vec![external.clone(), song.clone()],
        next: None,
    };
    browser.loaded(&s, Ok(batch)).await;
    for append in [true, false] {
        assert!(browser.select(&s, &external.id, append).await.is_err());
    }
    let Selection::Play { tracks, index, .. } = browser.select(&s, &song.id, false).await.unwrap()
    else {
        panic!("missing playable selection");
    };
    assert_eq!(tracks, [song]);
    assert_eq!(index, 0);
}

#[tokio::test]
async fn services_without_a_chart_show_saved_music_on_their_home_page() {
    let temp = tempfile::tempdir().unwrap();
    let (events, _receiver) = mpsc::channel(20);
    let mut s = Services::new(temp.path().join("store"), events).unwrap();
    s.providers.register(super::TestProvider).unwrap();
    let song = nightingale::core::Track {
        id: "test:32".into(),
        provider: "test".into(),
        source_id: "32".into(),
        title: "Morning".into(),
        ..Default::default()
    };
    s.db.upsert(song.clone()).await.unwrap();
    let idx = query::providers(&s)
        .position(|p| p.id() == "test" && !p.capabilities().recommendations)
        .unwrap();
    let mut browser = Browser::default();
    let page = Page::search(&s, "", idx as i64 + 1).unwrap();
    browser.open(&s, page).await;
    let batch = browser.pending.next().await.unwrap().unwrap();
    assert_eq!(batch.tracks, [song]);
}

#[tokio::test]
async fn one_remote_failure_keeps_successful_combined_results_usable() {
    let temp = tempfile::tempdir().unwrap();
    let (events, mut rx) = mpsc::channel(20);
    let s = Services::new(temp.path().join("store"), events).unwrap();
    let mut browser = Browser::default();
    browser.page = Page::Search("songs".into(), None);
    let song = s
        .providers
        .track_link("https://example.net/test.mp3")
        .unwrap();
    let batch = Batch {
        tracks: vec![song],
        next: None,
    };
    browser.loaded(&s, Ok(batch)).await;
    browser.loaded(&s, Err("offline".into())).await;
    while let Ok(event) = rx.try_recv() {
        let json: Value = serde_json::from_str(&event).unwrap();
        assert_ne!(json["type"], "message");
    }
}
