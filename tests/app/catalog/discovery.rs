use super::*;
use crate::app::{Dialog, Field, Library, Player, RemotePage, Scope};
use crate::plugins::providers::{CatalogItem, CatalogKind, CatalogPage};

#[path = "search_tabs.rs"]
mod search_tabs;

struct Records(&'static str);

fn item(kind: CatalogKind, id: &str, title: &str) -> CatalogItem {
    CatalogItem {
        kind,
        id: id.into(),
        title: title.into(),
        subtitle: String::new(),
        year: None,
    }
}

impl MusicProvider for Records {
    fn id(&self) -> &'static str {
        self.0
    }

    fn name(&self) -> &'static str {
        self.0
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            artists: true,
            albums: true,
            ..Default::default()
        }
    }

    fn search_catalog(
        &self,
        kind: CatalogKind,
        query: String,
        offset: usize,
        limit: usize,
    ) -> Call<'_, Vec<CatalogItem>> {
        assert_eq!((query.as_str(), offset, limit), ("Луна", 0, 10));
        Box::pin(async move { Ok(vec![item(kind, "42", "Луна")]) })
    }

    fn browse(&self, entry: CatalogItem) -> Call<'_, CatalogPage> {
        let service = Service(self.0);
        Box::pin(async move {
            Ok(match entry.kind {
                CatalogKind::Artist => CatalogPage {
                    title: entry.title,
                    items: vec![item(CatalogKind::Album, "12", "Альбом")],
                    tracks: vec![service.track("hit")],
                    ..Default::default()
                },
                CatalogKind::Album => {
                    assert_eq!(entry.id, "12");
                    CatalogPage {
                        title: entry.title,
                        tracks: vec![service.track("b"), service.track("a")],
                        ..Default::default()
                    }
                }
            })
        })
    }
}

async fn load(model: &mut Model, page: Page) {
    let _ = model.update(Message::Navigate(page.clone()));
    let result = fetch(model.db.clone(), model.providers.clone(), page, 0).await;
    let _ = model.loaded(model.catalog.generation, result);
}

#[tokio::test]
async fn typed_results_keep_namesakes_separate_and_album_actions_preserve_order() {
    let (_temp, mut model) = opened_catalog().await;
    model.providers = ProviderRegistry::default();
    model.providers.register(Records("one")).unwrap();
    model.providers.register(Records("two")).unwrap();
    model.providers.register(Service("tracks-only")).unwrap();
    let mut query = SearchQuery::from("Луна");
    query.scope.kind = Some(CatalogKind::Artist);
    assert_eq!(query.services(&model.providers), ["one", "two"]);
    load(&mut model, Page::Search(query.clone())).await;
    let ticket = model.catalog.generation;
    for id in ["one", "two"] {
        let found = search::remote(
            model.db.clone(),
            model.providers.clone(),
            query.clone(),
            id,
            0,
        )
        .await;
        let _ = model.update(Message::Remote(ticket, 0, id, found));
        assert_eq!(model.catalog.show_loading, id == "one");
    }
    assert_eq!(model.catalog.items.len(), 2);
    let (id, artist) = model.catalog.items[1].clone();
    let page = Page::Browse(id, artist);
    load(&mut model, page.clone()).await;
    assert!(!model.catalog.show_tracks);
    assert_eq!(model.rows()[0].id, "two:hit");
    let _ = model.update(Message::ShowTracks(true));
    assert!(model.catalog.show_tracks);
    let (id, album) = model.catalog.items[0].clone();
    load(&mut model, Page::Browse(id, album)).await;
    assert!(model.catalog.parents.last() == Some(&page));
    assert!(model.catalog.items.is_empty());
    assert!(model.db.playlists().await.unwrap().is_empty());
    let current = Service("one").track("current");
    model.player.queue.push(current.clone());
    model.player.position = 2_000;
    let _ = model.update(Message::Player(Player::AppendAlbum));
    assert_eq!(&model.player.queue.tracks[1..], model.rows());
    let _ = model.update(Message::Player(Player::AppendAlbum));
    assert_eq!(&model.player.queue.tracks[1..], model.rows());
    assert!(!matches!(model.notice, Some((true, _))));
    assert_eq!(model.player.queue.current(), Some(&current));
    assert_eq!(model.player.position, 2_000);
    let _ = model.update(Message::Dialog(Some(Dialog::CopyPlaylist)));
    assert_eq!(model.playlist_name, "Альбом");
    let _ = model.update(Message::Dialog(Some(Dialog::AddAlbum)));
    assert_eq!(model.update(Message::Library(Library::Add(1))).units(), 1);
    let _ = model.update(Message::Remote(ticket, 0, "one", Err("stale".into())));
    assert_eq!(model.rows()[0].id, "two:b");
    assert_eq!(model.rows()[1].id, "two:a");
}

#[tokio::test]
async fn only_matching_services_receive_a_query_and_a_failed_provider_can_retry() {
    let (_temp, mut model) = opened_catalog().await;
    model.providers = ProviderRegistry::default();
    model.providers.register(Records("one")).unwrap();
    model.providers.register(Records("two")).unwrap();
    let mut query = SearchQuery::from("Луна");
    query.scope = Scope {
        kind: Some(CatalogKind::Album),
        provider: Some("two"),
    };
    assert_eq!(query.services(&model.providers), ["two"]);
    let _ = model.update(Message::SearchKind(query.scope.kind));
    let _ = model.update(Message::Input(Field::Search, query.text.clone()));
    let _ = model.update(Message::Navigate(Page::Service("two")));
    let _ = model.update(Message::Find);
    assert!(model.catalog.pending_page == Some(Page::Search(query.clone())));
    query.scope.provider = None;
    load(&mut model, Page::Search(query.clone())).await;
    let ticket = model.catalog.generation;
    let entry = item(CatalogKind::Album, "1", "Луна");
    let first = Matches::Items(vec![entry.clone(); 10]);
    let _ = model.update(Message::Remote(ticket, 0, "one", Ok(first)));
    let _ = model.update(Message::Remote(ticket, 0, "two", Err("offline".into())));
    assert_eq!(model.catalog.items.len(), 1);
    assert_eq!(model.catalog.remote_page, Some(RemotePage::Next(10)));
    let _ = model.update(Message::MoreRemote(ticket, RemotePage::Next(10)));
    let _ = model.update(Message::Remote(ticket, 0, "one", Err("stale".into())));
    assert!(model.catalog.show_loading);
    assert_ne!(model.notice, Some((true, "stale".into())));
    let _ = model.update(Message::Remote(
        ticket,
        10,
        "one",
        Ok(Matches::Items(vec![])),
    ));
    assert_eq!(model.catalog.remote_page, Some(RemotePage::Retry(0)));
    let _ = model.update(Message::MoreRemote(ticket, RemotePage::Retry(0)));
    let _ = model.update(Message::Remote(
        ticket,
        0,
        "two",
        Ok(Matches::Items(vec![entry])),
    ));
    assert_eq!(model.catalog.items.len(), 2);
    assert_eq!(model.catalog.remote_page, None);
    query.text = "https://unknown.example/?private=1".into();
    assert!(query.services(&model.providers).is_empty());
}

#[tokio::test]
async fn album_results_from_every_service_and_page_are_sorted_newest_first() {
    let (_temp, mut model) = opened_catalog().await;
    model.providers = ProviderRegistry::default();
    model.providers.register(Records("one")).unwrap();
    model.providers.register(Records("two")).unwrap();
    let mut query = SearchQuery::from("Луна");
    query.scope.kind = Some(CatalogKind::Album);
    load(&mut model, Page::Search(query)).await;
    let ticket = model.catalog.generation;
    let albums = |rows: &[(&str, Option<u16>)]| {
        let rows = rows.iter().map(|&(id, year)| CatalogItem {
            year,
            ..item(CatalogKind::Album, id, "Луна")
        });
        Ok(Matches::Items(rows.collect()))
    };
    let ids = |model: &Model| -> Vec<String> {
        let items = model.catalog.items.iter();
        items.map(|(_, album)| album.id.clone()).collect()
    };
    let mut first = vec![("a", Some(2020)), ("b", None), ("c", Some(2026))];
    first.extend(["d", "e", "f", "g", "h", "i", "j"].map(|id| (id, Some(2018))));
    let _ = model.update(Message::Remote(ticket, 0, "one", albums(&first)));
    let second = [("k", Some(2025)), ("l", Some(2020))];
    let _ = model.update(Message::Remote(ticket, 0, "two", albums(&second)));
    let sorted = ["c", "k", "a", "l", "d", "e", "f", "g", "h", "i", "j", "b"];
    assert_eq!(ids(&model), sorted);
    let _ = model.update(Message::MoreRemote(ticket, RemotePage::Next(10)));
    let next = albums(&[("m", Some(2027)), ("n", None)]);
    let _ = model.update(Message::Remote(ticket, 10, "one", next));
    let ids = ids(&model);
    assert_eq!(ids[..2], ["m", "c"]);
    assert_eq!(ids[12..], ["b", "n"]);
}

#[cfg(feature = "hitmo")]
#[tokio::test]
async fn artist_url_routes_from_search_and_link_dialog_without_text_search() {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let boot = Bootstrap::isolated(storage).unwrap();
    let (mut model, _startup) = Arc::new(boot).start().unwrap();
    let url = "https://music.hitmo.net/artists/4443713/albums";
    let _ = model.update(Message::Input(Field::Search, url.into()));
    let _ = model.update(Message::Navigate(Page::Service("hitmo")));
    assert!(model.catalog.pending_page == Some(Page::Service("hitmo")));
    assert_eq!(model.catalog.query, url);
    let _ = model.update(Message::Find);
    let target = model.catalog.pending_page.clone().unwrap();
    assert!(
        matches!(&target, Page::Browse("hitmo", i) if i.kind == CatalogKind::Artist && i.id == "4443713")
    );
    let _ = model.update(Message::Input(Field::Link, url.into()));
    let _ = model.update(Message::Library(Library::Link(false)));
    assert!(model.catalog.page == target);
    let _ = model.update(Message::Provider("hitmo", false));
    assert!(Page::from_link(&model.providers, url).is_none());
}
