use super::{Message, Page, Service, Track, fetch, opened_catalog};
use crate::app::catalog::{Filter, Rule, Sort};
use crate::app::{Dialog, Library};

fn song(id: &str, artist: &str) -> Track {
    Track {
        artist: artist.into(),
        favorite: true,
        ..Service("test").track(id)
    }
}

#[tokio::test]
async fn artist_picker_includes_credited_performers_when_a_channel_uploaded_the_song() {
    let (_temp, mut model) = opened_catalog().await;
    model.catalog.page = Page::Favorites;
    let mut uploaded = song("Маяк & Луна — Весна", "Музыкальный канал");
    let mut local = song("Зима — новая версия", "Лёд");
    local.provider = "local".into();
    uploaded.provider = "youtube".into();
    model.catalog.tracks = vec![local, uploaded.clone()];
    let _ = model.update(Message::Filter(Filter::OpenArtists));
    let picker = &model.catalog.filters.picker;
    assert!(picker.names.iter().any(|(_, name)| name == "Луна"));
    assert!(!picker.names.iter().any(|(_, name)| name == "Зима"));
    let _ = model.update(Message::Filter(Filter::Artist(Some("Луна".into()))));
    assert_eq!(model.ordered_rows().collect::<Vec<_>>(), [&uploaded]);
}

#[tokio::test]
async fn smart_lists_update_with_the_source_and_keep_their_saved_order_after_filtering() {
    let (_temp, mut model) = opened_catalog().await;
    let db = &model.db;
    let source = db.create_playlist("Source".into()).await.unwrap();
    let first = song("Осень", "Маяк");
    let later = song("Весна", "Маяк и Луна");
    let external = song("Зима", "МАЯК");
    db.add_track(source, first.clone()).await.unwrap();
    db.add_track(source, song("Снег", "Другой")).await.unwrap();
    db.upsert(external.clone()).await.unwrap();
    let rule = Rule {
        artist: Some("Маяк".into()),
        favorites: true,
        sort: Sort::Title,
        ..Rule::default()
    };
    let json = serde_json::to_string(&rule).unwrap();
    let mix = db
        .create_smart("Mix".into(), Some(source), json.clone())
        .await
        .unwrap();
    let all = db.create_smart("All".into(), None, json).await.unwrap();
    let page = Page::Smart(mix, "Mix".into());
    let load = |page| fetch(model.db.clone(), model.providers.clone(), page, 0);
    assert_eq!(
        load(page.clone()).await.unwrap().tracks,
        std::slice::from_ref(&first)
    );
    db.add_track(source, later.clone()).await.unwrap();
    let results = load(page.clone()).await.unwrap();
    assert_eq!(results.tracks, [later.clone(), first.clone()]);
    db.favorite(first.id.clone(), false).await.unwrap();
    assert_eq!(
        load(Page::Smart(all, "All".into())).await.unwrap().tracks,
        [later.clone(), external]
    );
    assert_eq!(
        load(page.clone()).await.unwrap().tracks,
        std::slice::from_ref(&later)
    );

    let _ = model.navigate(page.clone());
    let _ = model.loaded(model.catalog.generation, Ok(results));
    assert!(model.catalog.playlist_page(mix, "Mix") == page);
    assert_eq!(model.config.recent_playlists[0], mix);
    let _ = model.update(Message::Filter(Filter::Query("ВЕС".into())));
    assert_eq!(model.ordered_rows().next(), Some(&later));
    let _ = model.update(Message::Filter(Filter::Reset));
    assert_eq!(model.rows(), [later, first]);
}

#[tokio::test]
async fn saving_rules_is_only_available_for_a_collection_or_an_owned_playlist() {
    let (_temp, mut model) = opened_catalog().await;
    for (page, expected) in [
        (Page::Favorites, 1),
        (Page::Playlist(3, "List".into()), 1),
        (Page::PublicPlaylist("test", "public".into()), 0),
        (Page::Smart(5, "Mix".into()), 0),
        (Page::Queue, 0),
    ] {
        let _ = model.navigate(page);
        let _ = model.show_dialog(Some(Dialog::SmartPlaylist));
        model.playlist_name = "New".into();
        let create = Message::Library(Library::CreateSmart);
        assert_eq!(model.update(create.clone()).units(), expected);
        assert_eq!(model.update(create).units(), 0);
    }
}
