use super::{Message, Page, Service, fetch, opened_catalog};
use crate::app::Player;
use crate::app::service_order::tests::EXTERNAL;

#[tokio::test]
async fn search_in_bookmarks_is_local_and_limited_to_the_selected_service() {
    let (_temp, mut model) = opened_catalog().await;
    model.providers.register(EXTERNAL).unwrap();
    let mut expected = Service(EXTERNAL.0).track("red");
    expected.artist = "Маяк".into();
    for track in [
        expected.clone(),
        Service(EXTERNAL.0).track("blue"),
        Service("other").track("Маяк"),
    ] {
        model.db.upsert(track).await.unwrap();
    }
    model.catalog.query = "мая".into();
    let _ = model.find(Some(Page::Service(EXTERNAL.0)));
    let page = model.catalog.target().clone();
    let Page::Search(query) = &page else {
        panic!("expected local service search");
    };
    assert!(query.services(&model.providers).is_empty());
    let results = fetch(model.db.clone(), model.providers.clone(), page, 0)
        .await
        .unwrap();
    assert_eq!(results.tracks, [expected]);
    assert!(!results.more);
}

#[cfg(feature = "services")]
#[tokio::test]
async fn unavailable_services_do_not_enter_the_queue_but_local_copies_can_play() {
    let (_temp, mut model) = opened_catalog().await;
    let unavailable = Service("deezer").track("track/12");
    let song = Service("bandcamp").track("band/track/song");
    let mut local = Service("deezer").track("track/23");
    local.local_path = Some("music/own-copy.mp3".into());
    model.catalog.page = Page::Playlist(3, "Mixed".into());
    model.catalog.tracks = vec![song.clone(), unavailable, local.clone()];
    let _ = model.update(Message::Player(Player::Play(0)));
    let context = model.player.queue.context.as_ref().unwrap();
    assert_eq!(context.list.tracks, [song.clone(), local]);
    let _ = model.update(Message::Player(Player::Play(1)));
    assert_eq!(model.player.queue.current(), Some(&song));
}

#[tokio::test]
async fn external_links_stay_out_of_playback_until_a_local_copy_is_attached() {
    let (_temp, mut model) = opened_catalog().await;
    model.providers.register(EXTERNAL).unwrap();
    let link = Service(EXTERNAL.0).track("saved");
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
    let (_temp, mut model) = opened_catalog().await;
    model.providers.register(EXTERNAL).unwrap();
    let page = |offset| {
        fetch(
            model.db.clone(),
            model.providers.clone(),
            Page::Service(EXTERNAL.0),
            offset,
        )
    };
    assert!(page(0).await.unwrap().tracks.is_empty());
    let mut tracks: Vec<_> = (0..201)
        .rev()
        .map(|i| Service(EXTERNAL.0).track(&format!("track:{i:022}")))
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
    assert!(
        first
            .tracks
            .iter()
            .all(|track| track.provider == EXTERNAL.0)
    );
    let last = page(first.local_count).await.unwrap();
    assert!(last.append && !last.more);
    assert_eq!(last.tracks.len(), 1);
    assert!(first.tracks.last().unwrap().title < last.tracks[0].title);
    model.providers.apply_disabled(&[EXTERNAL.0.into()].into());
    assert!(page(0).await.is_err());
}

#[cfg(feature = "spotify")]
#[tokio::test]
async fn spotify_is_only_available_in_settings_until_sign_in_succeeds() {
    use crate::app::Dialog;
    let (_temp, mut model) = opened_catalog().await;
    let song = Service("spotify").track("track:1301WleyT98MSxVHPZCA6M");
    model.db.upsert(song.clone()).await.unwrap();
    assert!(model.providers.registered_service("spotify").is_some());
    let disabled = |model: &super::Model| {
        assert!(model.config.disabled_providers.contains("spotify"));
        assert!(model.sidebar_services().iter().all(|p| p.id() != "spotify"));
        assert!(!model.providers.can_stream(&song));
    };
    disabled(&model);
    let _ = model.update(Message::Provider("spotify", true));
    assert!(matches!(model.dialog, Some(Dialog::Account("spotify", _))));
    disabled(&model);
    let _ = model.update(Message::Escape);
    assert!(model.dialog.is_none());
    disabled(&model);
    let home = fetch(model.db.clone(), model.providers.clone(), Page::Home, 0)
        .await
        .unwrap();
    assert!(home.tracks.is_empty());
}
