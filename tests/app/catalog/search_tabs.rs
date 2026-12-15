use super::*;

fn pending_search(model: &Model) -> &SearchQuery {
    let Some(Page::Search(query)) = &model.catalog.pending_page else {
        panic!("expected a search");
    };
    query
}

async fn load_search(model: &mut Model) -> u64 {
    let query = pending_search(model).clone();
    let ticket = model.catalog.generation;
    let result = fetch(
        model.db.clone(),
        model.providers.clone(),
        Page::Search(query),
        0,
    )
    .await;
    let _ = model.loaded(ticket, result);
    ticket
}

#[tokio::test]
async fn artist_search_replaces_the_pending_service_and_includes_local_tracks() {
    let (_temp, mut model) = opened_catalog().await;
    for service in ["one", "two"] {
        model.providers.register(Service(service)).unwrap();
    }
    let mut track = Service("one").track("first");
    track.artist = "Луна".into();
    model.db.upsert(track.clone()).await.unwrap();
    let _ = model.update(Message::Navigate(Page::Service("one")));
    let previous = model.catalog.generation;
    let _ = model.update(Message::FindArtist(track.artist.clone()));
    let services = pending_search(&model).services(&model.providers);
    assert!(services.contains(&"one") && services.contains(&"two"));
    let _ = model.update(Message::ShowLoading(previous));
    load_search(&mut model).await;
    assert!(model.catalog.page == Page::Search("Луна".into()));
    assert_eq!(model.rows(), &[track]);
}

#[tokio::test]
async fn invalid_artist_metadata_cannot_open_links_or_replace_a_search() {
    let (_temp, mut model) = opened_catalog().await;
    model.catalog.query = "черновик".into();
    let generation = model.catalog.generation;
    for name in ["  ", "https://example.org/song", "A\nB", &"a".repeat(4097)] {
        let _ = model.update(Message::FindArtist(name.into()));
        assert_eq!(model.catalog.generation, generation);
        assert_eq!(model.catalog.query, "черновик");
        assert!(model.catalog.pending_page.is_none());
    }
}

#[tokio::test]
async fn switching_services_restores_rows_scroll_and_pagination_without_reusing_request_ids() {
    let (_temp, mut model) = opened_catalog().await;
    model.providers = ProviderRegistry::default();
    model.providers.register(Service("one")).unwrap();
    model.providers.register(Service("two")).unwrap();
    let _ = model.update(Message::Input(Field::Search, "song".into()));
    let _ = model.update(Message::Navigate(Page::Service("one")));
    let first = load_search(&mut model).await;
    let songs: Vec<_> = (0..10)
        .map(|i| Service("one").track(&i.to_string()))
        .collect();
    let _ = model.update(Message::Remote(
        first,
        0,
        "one",
        Ok(Matches::Tracks(songs.clone())),
    ));
    let _ = model.update(Message::Player(Player::Play(3)));
    let _ = model.update(Message::Scroll(4, 3));
    let _ = model.update(Message::Navigate(Page::Service("two")));
    let second = load_search(&mut model).await;
    let other = Service("two").track("other");
    let _ = model.update(Message::Remote(
        second,
        0,
        "two",
        Ok(Matches::Tracks(vec![other.clone()])),
    ));
    let _ = model.update(Message::Navigate(Page::Service("one")));
    let restored = model.catalog.generation;
    assert_ne!(restored, first);
    assert_ne!(restored, second);
    assert!(model.catalog.request.is_none() && model.catalog.pending_page.is_none());
    assert_eq!(model.catalog.list_id, first);
    assert_eq!(model.catalog.first, 4);
    assert_eq!(model.rows(), songs);
    let page = RemotePage::Next(10);
    assert_eq!(model.catalog.remote_page, Some(page));
    let _ = model.update(Message::MoreRemote(restored, page));
    assert!(model.catalog.request.is_some());
    let _ = model.update(Message::Remote(
        restored,
        10,
        "one",
        Ok(Matches::Tracks(vec![Service("one").track("extra")])),
    ));
    assert_eq!(model.rows().len(), 11);
    let context = model.player.queue.context.as_ref().unwrap();
    assert_eq!(context.list.tracks, model.rows());
    assert_eq!(context.list.index, 3);
    let _ = model.update(Message::Navigate(Page::Service("two")));
    assert_eq!(model.rows(), &[other]);
    assert_eq!(model.catalog.first, 0);
    assert_eq!(model.catalog.list_id, second);
    let _ = model.update(Message::Refresh);
    assert_eq!(pending_search(&model).scope.provider, Some("two"));
    let _ = model.update(Message::Navigate(Page::Service("one")));
    assert_eq!(model.rows().len(), 11);
    let _ = model.update(Message::Find);
    assert_eq!(pending_search(&model).scope.provider, Some("one"));
}

#[tokio::test]
async fn all_services_restores_typed_items_and_cancels_the_outgoing_request() {
    let (_temp, mut model) = opened_catalog().await;
    model.providers = ProviderRegistry::default();
    model.providers.register(Records("one")).unwrap();
    let _ = model.update(Message::SearchKind(Some(CatalogKind::Artist)));
    let _ = model.update(Message::Input(Field::Search, "Луна".into()));
    let _ = model.update(Message::Navigate(Page::Home));
    let all = load_search(&mut model).await;
    let entry = item(CatalogKind::Artist, "42", "Луна");
    let _ = model.update(Message::Remote(
        all,
        0,
        "one",
        Ok(Matches::Items(vec![entry.clone()])),
    ));
    let _ = model.update(Message::Navigate(Page::Service("one")));
    let pending = load_search(&mut model).await;
    let _ = model.update(Message::Navigate(Page::Home));
    let _ = model.update(Message::Remote(pending, 0, "one", Err("stale".into())));
    assert!(model.catalog.request.is_none() && !model.catalog.show_loading);
    assert!(model.catalog.items == [("one", entry)]);
    assert_eq!(model.catalog.list_id, all);
    assert!(model.notice.is_none());
    let _ = model.update(Message::Navigate(Page::Service("one")));
    assert_eq!(pending_search(&model).scope.provider, Some("one"));
    let _ = model.update(Message::SearchKind(Some(CatalogKind::Album)));
    let _ = model.update(Message::Navigate(Page::Home));
    assert_eq!(pending_search(&model).scope.kind, Some(CatalogKind::Album));
}

#[tokio::test]
async fn failed_searches_and_invalidated_tabs_are_reloaded() {
    let (_temp, mut model) = opened_catalog().await;
    model.providers.register(Service("one")).unwrap();
    let _ = model.update(Message::Input(Field::Search, "song".into()));
    for result in [Err("offline".into()), Ok(Matches::Tracks(Vec::new()))] {
        let _ = model.update(Message::Navigate(Page::Service("one")));
        let ticket = load_search(&mut model).await;
        let success = result.is_ok();
        let _ = model.update(Message::Remote(ticket, 0, "one", result));
        let _ = model.update(Message::Navigate(Page::Queue));
        if success {
            model.catalog.invalidate_tabs();
        }
        let _ = model.update(Message::Navigate(Page::Service("one")));
        assert_eq!(pending_search(&model).scope.provider, Some("one"));
    }
}

#[tokio::test]
async fn tabs_use_the_latest_text_and_return_to_global_results() {
    let (_temp, mut model) = opened_catalog().await;
    for service in ["one", "two"] {
        model.providers.register(Service(service)).unwrap();
    }
    let _ = model.update(Message::Input(Field::Search, "  song  ".into()));
    let _ = model.update(Message::Navigate(Page::Service("one")));
    let query = pending_search(&model);
    assert_eq!(query.text, "song");
    assert_eq!(query.services(&model.providers), ["one"]);
    let previous = model.catalog.generation;

    let _ = model.update(Message::Input(Field::Search, "new song".into()));
    let _ = model.update(Message::Navigate(Page::Service("two")));
    let _ = model.update(Message::ShowLoading(previous));
    assert_eq!(pending_search(&model).text, "new song");
    assert_eq!(pending_search(&model).services(&model.providers), ["two"]);
    let _ = model.update(Message::ShowLoading(model.catalog.generation));
    let _ = model.update(Message::Navigate(Page::Home));
    assert!(pending_search(&model).scope == Scope::default());
    assert_eq!(pending_search(&model).text, "new song");
    let _ = model.update(Message::Find);
    assert!(pending_search(&model).scope == Scope::default());
}

#[tokio::test]
async fn enter_stays_scoped_and_loading_preserves_newer_edits() {
    let (_temp, mut model) = opened_catalog().await;
    model.providers.register(Service("one")).unwrap();
    let _ = model.update(Message::Navigate(Page::Service("one")));
    assert!(model.catalog.pending_page == Some(Page::Service("one")));
    let _ = model.update(Message::Input(Field::Search, "song".into()));
    let _ = model.update(Message::Find);
    assert_eq!(pending_search(&model).services(&model.providers), ["one"]);
    let _ = model.update(Message::Input(Field::Search, "song 2".into()));
    let _ = model.update(Message::ShowLoading(model.catalog.generation));
    assert_eq!(model.catalog.query, "song 2");
    let _ = model.update(Message::Find);
    assert_eq!(pending_search(&model).services(&model.providers), ["one"]);
    assert_eq!(pending_search(&model).text, "song 2");

    let _ = model.update(Message::Input(Field::Search, "   ".into()));
    let _ = model.update(Message::Find);
    assert!(model.catalog.pending_page == Some(Page::Service("one")));
    let _ = model.update(Message::Navigate(Page::Home));
    assert!(model.catalog.pending_page == Some(Page::Home));
}

#[tokio::test]
async fn changing_kind_after_a_link_does_not_resubmit_the_link() {
    let (_temp, mut model) = opened_catalog().await;
    let url = "https://unknown.example/track?private=1";
    let _ = model.update(Message::Input(Field::Search, url.into()));
    let _ = model.update(Message::Find);
    let ticket = model.catalog.generation;
    let _ = model.update(Message::ShowLoading(ticket));
    let kind = Some(CatalogKind::Album);
    let _ = model.update(Message::SearchKind(kind));
    assert_eq!(model.catalog.generation, ticket);
    assert_eq!(model.catalog.search_kind, kind);
    assert_eq!(model.catalog.query, url);
}

#[tokio::test]
async fn artist_search_stays_scoped_even_when_a_service_only_searches_tracks() {
    let (_temp, mut model) = opened_catalog().await;
    model.providers = ProviderRegistry::default();
    model.providers.register(Records("one")).unwrap();
    model.providers.register(Records("two")).unwrap();
    model.providers.register(Service("tracks")).unwrap();
    let kind = Some(CatalogKind::Artist);
    let _ = model.update(Message::SearchKind(kind));
    let _ = model.update(Message::Input(Field::Search, "Луна".into()));
    let _ = model.update(Message::Find);
    assert_eq!(
        pending_search(&model).services(&model.providers),
        ["one", "two"]
    );
    for id in ["one", "tracks", "two"] {
        let _ = model.update(Message::Navigate(Page::Service(id)));
        let query = pending_search(&model);
        assert_eq!(query.text, "Луна");
        assert_eq!(query.scope.kind, kind);
        assert_eq!(query.scope.provider, Some(id));
        let services = query.services(&model.providers);
        if id == "tracks" {
            assert!(services.is_empty());
        } else {
            assert_eq!(services, [id]);
        }
        let _ = model.update(Message::ShowLoading(model.catalog.generation));
    }
    let _ = model.update(Message::Navigate(Page::Home));
    assert_eq!(pending_search(&model).scope.kind, kind);
    assert_eq!(
        pending_search(&model).services(&model.providers),
        ["one", "two"]
    );
}

#[cfg(feature = "spotify")]
#[tokio::test]
async fn spotify_search_is_scoped_to_the_native_catalog_after_login() {
    let (_temp, mut model) = opened_catalog().await;
    let (provider, confirm) = crate::plugins::providers::SpotifyProvider::with_test_login();
    model.providers = ProviderRegistry::default();
    model.providers.register(provider).unwrap();
    model.providers.register(Service("other")).unwrap();
    model
        .providers
        .apply_disabled(&model.config.disabled_providers);
    confirm();
    let _ = model.update(Message::Provider("spotify", true));
    assert!(model.sidebar_services().iter().any(|p| p.id() == "spotify"));
    let _ = model.update(Message::Input(Field::Search, "Луна".into()));
    let _ = model.update(Message::Navigate(Page::Service("spotify")));
    assert_eq!(
        pending_search(&model).services(&model.providers),
        ["spotify"]
    );
    let _ = model.update(Message::Find);
    assert_eq!(
        pending_search(&model).services(&model.providers),
        ["spotify"]
    );
    assert_eq!(model.catalog.query, "Луна");
    let _ = model.update(Message::Provider("spotify", false));
    assert!(model.providers.find("spotify").is_none());
    assert!(model.catalog.pending_page.is_none());
}
