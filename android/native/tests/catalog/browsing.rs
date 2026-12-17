use super::{App, MusicProvider, Selection, TestProvider};
use crate::Services;
use crate::catalog::browser::Browser;
use crate::catalog::query::Page;
use futures::StreamExt;
use nightingale::plugins::providers::DirectProvider;
use std::time::Duration;
use tokio::sync::mpsc;
use tokio::time::timeout;

#[tokio::test]
async fn remote_provider_cannot_claim_a_local_copy() {
    let mut app = App::start().await;
    let provider = app.start_search().await;
    app.send("search", "spoof", provider).await;
    app.expect(|e| {
        e["type"] == "message" && e["message"] == "Сервис вернул недопустимый источник трека"
    })
    .await;
}

#[tokio::test]
async fn home_discovers_unheard_songs_without_listing_casual_plays() {
    let temp = tempfile::tempdir().unwrap();
    let (events, _receiver) = mpsc::channel(16);
    let mut services = Services::new(temp.path().join("store"), events).unwrap();
    services.providers = Default::default();
    services.providers.register(TestProvider).unwrap();
    let mut songs = TestProvider.search("songs".into(), 0, 1).await.unwrap();
    let played = songs.pop().unwrap();
    services.db.record_playback(played.clone()).await.unwrap();
    let home = Page::browse("home", 0).unwrap();
    let casual = home.clone().load(services.clone(), 0).await.unwrap();
    assert!(casual.tracks.is_empty());

    services.db.favorite(played.id.clone(), true).await.unwrap();
    services.search_artists = false;
    let disabled = home.clone().load(services.clone(), 0).await.unwrap();
    assert!(disabled.tracks.is_empty());
    services.search_artists = true;
    let mut browser = Browser::default();
    browser.open(&services, home.clone()).await;
    let picks = browser.pending.next().await.unwrap().unwrap();
    assert!(picks.next.is_none());
    assert!(!picks.tracks.is_empty());
    for song in &picks.tracks {
        assert_eq!(song.artist, played.artist);
        assert_ne!(song.id, played.id);
    }
    browser.loaded(&services, Ok(picks)).await;
    browser.open(&services, home).await;
    browser.open(&services, Page::All).await;
    let local = browser.pending.next().await.unwrap().unwrap();
    assert!(browser.pending.is_empty());
    assert_eq!(local.tracks.len(), 1);
    assert_eq!(local.tracks[0].id, played.id);
}

#[tokio::test]
async fn local_pages_preserve_selection_and_append_uses_a_single_track() {
    let temp = tempfile::tempdir().unwrap();
    let (events, _receiver) = mpsc::channel(16);
    let services = Services::new(temp.path().join("store"), events).unwrap();
    let rows = (0..124)
        .map(|n| DirectProvider::track(&format!("https://example.net/{n:03}.mp3")).unwrap())
        .collect::<Vec<_>>();
    let id = rows[120].id.clone();
    services
        .db
        .import_playlist("Songs".to_owned(), rows)
        .await
        .unwrap();
    let mut browser = Browser::default();
    browser
        .open(&services, Page::browse("all", 0).unwrap())
        .await;
    let first = browser.pending.next().await.unwrap().unwrap();
    assert_eq!(first.tracks.len(), 100);
    browser.loaded(&services, Ok(first)).await;
    browser.more(&services).await;
    let second = browser.pending.next().await.unwrap().unwrap();
    assert_eq!(second.tracks.len(), 24);
    browser.loaded(&services, Ok(second)).await;
    for (append, size, selected) in [(true, 1, 0), (false, 124, 120)] {
        let selection = browser.select(&services, &id, append).await.unwrap();
        let Selection::Play {
            tracks,
            index,
            append: flag,
        } = selection
        else {
            panic!("expected selection");
        };
        assert_eq!(tracks.len(), size);
        assert_eq!(index, selected);
        assert_eq!(tracks[index].id, id);
        assert_eq!(flag, append);
    }
}

#[tokio::test]
async fn invalid_token_is_not_echoed_and_sign_out_is_forwarded_to_player() {
    let mut app = App::start().await;
    app.start_search().await;
    app.send("login", "not a valid token", 0).await;
    let error = app.expect(|e| e["type"] == "message").await;
    assert!(!error.to_string().contains("not a valid token"));
    app.send("logout", "", 0).await;
    let item = timeout(Duration::from_secs(3), app.player.recv()).await;
    assert!(matches!(item, Ok(Some(Selection::SignedOut("yandex")))));
    app.expect(|e| e["type"] == "library" && e["yandex"] == false)
        .await;
}
