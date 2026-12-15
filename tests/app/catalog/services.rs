use super::{Message, Page, Service, fetch, opened_catalog};
use crate::app::{Library, Player};

#[tokio::test]
async fn external_links_stay_out_of_playback_until_a_local_copy_is_attached() {
    let (_temp, mut model) = opened_catalog().await;
    let link = model
        .providers
        .track_link("https://open.spotify.com/track/1301WleyT98MSxVHPZCA6M")
        .unwrap();
    let mut local = Service("local").track("local");
    local.local_path = Some("music/first.mp3".into());
    let mut attached = link.clone();
    attached.local_path = Some("music/own-copy.mp3".into());
    model.catalog.page = Page::Playlist(3, "Mixed".into());
    model.catalog.tracks = vec![link.clone(), local.clone(), link, attached.clone()];
    for action in [Player::Play(0), Player::Append(2), Player::Next(0)] {
        let _ = model.update(Message::Player(action));
        assert!(model.player.queue.tracks.is_empty());
    }
    let _ = model.update(Message::Player(Player::Play(3)));
    assert_eq!(model.player.queue.current(), Some(&attached));
    let context = model.player.queue.context.as_ref().unwrap();
    assert_eq!(context.list.tracks, [local, attached.clone()]);
    assert_eq!(model.player.queue.tracks, [attached]);
}

#[tokio::test]
async fn service_without_recommendations_pages_only_its_saved_links_offline() {
    let (_temp, model) = opened_catalog().await;
    let page = |offset| {
        fetch(
            model.db.clone(),
            model.providers.clone(),
            Page::Service("spotify"),
            offset,
        )
    };
    assert!(page(0).await.unwrap().tracks.is_empty());
    let mut tracks: Vec<_> = (0..201)
        .rev()
        .map(|i| Service("spotify").track(&format!("track:{i:022}")))
        .collect();
    tracks.push(Service("other").track("another song"));
    model
        .db
        .import_playlist("mix".into(), tracks)
        .await
        .unwrap();

    let first = page(0).await.unwrap();
    assert!(first.more);
    assert_eq!(first.tracks.len(), 200);
    assert!(first.tracks.iter().all(|track| track.provider == "spotify"));
    let last = page(first.local_count).await.unwrap();
    assert!(last.append && !last.more);
    assert_eq!(last.tracks.len(), 1);
    assert!(first.tracks.last().unwrap().title < last.tracks[0].title);
    model.providers.apply_disabled(&["spotify".into()].into());
    assert!(page(0).await.is_err());
}

#[tokio::test]
async fn external_search_requires_an_active_service_and_plain_text() {
    let (_temp, mut model) = opened_catalog().await;
    let action = Message::Library(Library::ServiceSearch("spotify"));
    assert_eq!(model.update(action.clone()).units(), 0);
    model.catalog.page = Page::Service("spotify");
    for query in [
        "https://example.org/song?secret=value",
        "open.spotify.com/track/0123?si=private",
        "spotify:track:0123",
        "Chopin\n",
        "a\nb",
        &"x".repeat(1025),
    ] {
        model.catalog.query = query.into();
        assert_eq!(model.update(action.clone()).units(), 0);
        assert!(matches!(model.notice.take(), Some((true, _))));
    }
    for query in ["", "Chopin"] {
        model.catalog.query = query.into();
        assert_eq!(model.update(action.clone()).units(), 1);
    }
    model.providers.apply_disabled(&["spotify".into()].into());
    assert_eq!(model.update(action).units(), 0);
}
