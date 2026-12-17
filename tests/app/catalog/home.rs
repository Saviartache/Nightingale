use super::{Message, Model, Page, Service, fetch, opened_catalog};

async fn refresh(model: &mut Model) -> u64 {
    let _ = model.update(Message::Refresh);
    let ticket = model.catalog.generation;
    let result = fetch(model.db.clone(), model.providers.clone(), Page::Home, 0).await;
    let _ = model.update(Message::Loaded(ticket, result));
    ticket
}

#[tokio::test]
async fn home_loads_playlists_immediately_and_keeps_picks_on_a_failed_refresh() {
    let (_temp, mut model) = opened_catalog().await;
    let id = model.db.create_playlist("Mix".into()).await.unwrap();
    let song = Service("test").track("new");
    model.catalog.tracks = vec![song.clone()];
    let ticket = refresh(&mut model).await;
    assert_eq!(model.catalog.playlists, [(id, "Mix".into())]);
    assert!(model.catalog.request.is_some() && model.catalog.show_loading);
    let _ = model.update(Message::HomeLoaded(ticket, Err("offline".into())));
    assert!(model.catalog.request.is_none() && !model.catalog.show_loading);
    assert_eq!(model.rows(), &[song]);
    assert_eq!(model.notice, Some((true, "offline".into())));
}

#[tokio::test]
async fn stale_home_results_cannot_replace_the_open_page_or_cancel_its_request() {
    let (_temp, mut model) = opened_catalog().await;
    let ticket = refresh(&mut model).await;
    let _ = model.update(Message::Navigate(Page::History));
    let stale = Service("test").track("stale");
    let _ = model.update(Message::HomeLoaded(ticket, Ok(vec![stale])));
    assert!(model.catalog.target() == &Page::History);
    assert!(model.catalog.request.is_some());
    assert!(model.rows().is_empty());
}

#[tokio::test]
async fn turning_off_artist_search_disables_automatic_home_queries() {
    let (_temp, mut model) = opened_catalog().await;
    model.config.search_artists = false;
    let _ = refresh(&mut model).await;
    assert!(model.catalog.request.is_none());
    assert!(!model.catalog.show_loading);
}
