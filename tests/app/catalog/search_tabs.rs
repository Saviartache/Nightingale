use super::*;

fn pending_search(model: &Model) -> &SearchQuery {
    let Some(Page::Search(query)) = &model.catalog.pending_page else {
        panic!("expected a search");
    };
    query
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
async fn external_search_keeps_the_query_for_the_explicit_service_button() {
    let (_temp, mut model) = opened_catalog().await;
    let _ = model.update(Message::Input(Field::Search, "Луна".into()));
    let _ = model.update(Message::Navigate(Page::Service("spotify")));
    assert!(model.catalog.pending_page == Some(Page::Service("spotify")));
    let _ = model.update(Message::Find);
    assert!(model.catalog.pending_page == Some(Page::Service("spotify")));
    assert_eq!(model.catalog.query, "Луна");
}
