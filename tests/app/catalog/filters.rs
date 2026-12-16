use super::{Message, Model, Page, Service, Track, fetch, opened_catalog};
use crate::app::catalog::{Filter, Rule, Sort};
use crate::app::{Dialog, Player};

fn songs() -> Vec<Track> {
    let mut tracks = Vec::new();
    for (id, artist, title, album, duration_ms, favorite) in [
        ("a", "Маяк", "Январь", "Зима", 450, true),
        ("b", "МАЯК и Океан", "Ночь", "Зима", 300, true),
        ("c", "Маяк", "Август", "Лето", 300, false),
        ("d", "Маяковский", "Январь", "Зима", 0, true),
    ] {
        tracks.push(Track {
            title: title.into(),
            artist: artist.into(),
            album: album.into(),
            duration_ms,
            favorite,
            ..Service("test").track(id)
        });
    }
    tracks
}

fn filter(model: &mut Model, action: Filter) -> Vec<String> {
    let _ = model.update(Message::Filter(action));
    model.ordered_rows().map(|t| t.source_id.clone()).collect()
}

#[test]
fn saved_rules_match_collaborations_and_use_stable_order_for_ties() {
    let mut rule = Rule {
        artist: Some("маяк".into()),
        sort: Sort::Duration,
        ..Rule::default()
    };
    let ids = |rule: &Rule| {
        rule.apply(songs())
            .0
            .into_iter()
            .map(|t| t.source_id)
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(&rule), ["b", "c", "a"]);
    rule.descending = true;
    assert_eq!(ids(&rule), ["a", "b", "c"]);
    rule.favorites = true;
    rule.query = "НОЧЬ зим".into();
    assert_eq!(ids(&rule), ["b"]);
}

#[tokio::test]
async fn playlist_search_does_not_change_global_search_or_source_order() {
    let (_temp, mut model) = opened_catalog().await;
    Service::playable(&mut model);
    let tracks = songs();
    let id = model
        .db
        .import_playlist("mix".into(), tracks.clone())
        .await
        .unwrap();
    let page = Page::Playlist(id, "mix".into());
    let _ = model.navigate(page.clone());
    let data = fetch(model.db.clone(), model.providers.clone(), page, 0).await;
    let _ = model.loaded(model.catalog.generation, data);
    model.catalog.query = "global".into();
    model.catalog.first = 40;
    let ticket = model.catalog.generation;
    assert_eq!(
        filter(&mut model, Filter::Sort(Sort::Title)),
        ["c", "b", "a", "d"]
    );
    assert_eq!(model.catalog.first, 0);
    assert_eq!(
        filter(&mut model, Filter::Query("ЗиМ".into())),
        ["b", "a", "d"]
    );
    assert_eq!(
        filter(&mut model, Filter::Artist(Some("Маяк".into()))),
        ["b", "a"]
    );
    let _ = model.update(Message::Player(Player::Play(model.row_slot(1))));
    let list = &model.player.queue.context.as_ref().unwrap().list;
    assert_eq!(list.tracks, [tracks[1].clone(), tracks[0].clone()]);
    assert_eq!(list.index, 1);
    assert_eq!(model.player.queue.tracks, [tracks[0].clone()]);
    let _ = model.update(Message::Details(model.row_slot(0)));
    assert!(matches!(model.dialog, Some(Dialog::Details(ref t)) if t.id == "test:b"));
    let _ = model.show_dialog(None);
    assert!(filter(&mut model, Filter::Query("missing".into())).is_empty());
    assert!(model.range().is_empty());
    assert_eq!(filter(&mut model, Filter::Reset), ["a", "b", "c", "d"]);
    assert_eq!(model.catalog.query, "global");
    assert_eq!(model.catalog.generation, ticket);
    assert_eq!(model.db.playlist(id).await.unwrap(), tracks);
}

#[tokio::test]
async fn editing_the_last_match_keeps_filters_available_until_reset_or_navigation() {
    let (_temp, mut model) = opened_catalog().await;
    model.catalog.page = Page::PublicPlaylist("test", "list".into());
    model.catalog.tracks = songs();
    let _ = model.update(Message::Filter(Filter::OpenArtists));
    let _ = model.update(Message::Filter(Filter::FindArtist("оКе".into())));
    let picker = &model.catalog.filters.picker;
    assert_eq!(picker.names.len(), 3);
    assert_eq!(picker.matches.len(), 1);
    let name = picker.names[picker.matches[0]].1.clone();
    assert_eq!(name, "Океан");
    assert_eq!(filter(&mut model, Filter::Artist(Some(name))), ["b"]);
    assert!(model.dialog.is_none());
    assert_eq!(filter(&mut model, Filter::Favorites), ["b"]);
    let mut track = model.rows()[model.row_slot(0)].clone();
    track.favorite = false;
    let _ = model.changed(track);
    assert!(model.range().is_empty());
    assert_eq!(model.ordered_rows().len(), 0);
    assert!(model.catalog.filters.rule.favorites);
    assert_eq!(filter(&mut model, Filter::Reset), ["a", "b", "c", "d"]);
    assert_eq!(filter(&mut model, Filter::Reverse), ["d", "c", "b", "a"]);
    let _ = model.navigate(Page::Queue);
    assert_eq!(model.catalog.filters.rule, Rule::default());
    assert_eq!(model.row_count(), 0);
}

#[tokio::test]
async fn searching_a_large_sorted_playlist_preserves_order_and_viewport_bounds() {
    use std::time::Instant;

    let (_temp, mut model) = opened_catalog().await;
    model.config.show_artwork = false;
    model.catalog.page = Page::Favorites;
    model.catalog.tracks = (0..20_000)
        .rev()
        .map(|i| Track {
            title: format!("Песня-{i:05}"),
            artist: format!("Артист {}", i % 200),
            local_path: Some("music/test.mp3".into()),
            ..Track::default()
        })
        .collect();
    let start = Instant::now();
    let _ = model.update(Message::Filter(Filter::Sort(Sort::Title)));
    let indexed = start.elapsed();
    let start = Instant::now();
    for (query, expected) in [
        ("Песня-1", 10_000),
        ("Песня-12", 1_000),
        ("Песня-123", 100),
        ("Песня-1234", 10),
        ("Песня-12345", 1),
        ("Песня-12", 1_000),
    ] {
        let _ = model.update(Message::Filter(Filter::Query(query.into())));
        assert_eq!(model.row_count(), expected);
        assert!(model.range().len() <= model.catalog.visible + 8);
    }
    let filtered = start.elapsed();
    assert_eq!(model.ordered_rows().next().unwrap().title, "Песня-12000");
    eprintln!("20k tracks, index + sort {indexed:?}, six searches {filtered:?}");
}
