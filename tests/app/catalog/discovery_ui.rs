use super::{CatalogItem, CatalogKind, Dialog, Model, Msg, Page, Player, Track, Transfer};
use super::{Scope, SearchQuery, glyph, icons, view};
use crate::app::ui::buttons::{click, model, renderer};
use crate::downloads::Download;
use uikit::{Renderer, mouse::Button};

fn item(kind: CatalogKind, id: &str, title: &str, subtitle: &str) -> CatalogItem {
    CatalogItem {
        kind,
        id: id.into(),
        title: title.into(),
        subtitle: subtitle.into(),
        year: None,
    }
}

fn songs() -> Vec<Track> {
    ["Первая", "Вторая"]
        .map(|title| {
            let url = format!("https://example.org/{title}.flac");
            let mut track = Download::direct(&url).unwrap().track;
            track.title = title.into();
            track
        })
        .into()
}

fn press(renderer: &Renderer, model: &Model, label: &str) -> Msg {
    let (_, messages) = click(renderer, view(model), label, Button::Left);
    let [message]: [Msg; 1] = messages.try_into().expect("one action per click");
    message
}

#[tokio::test]
async fn title_artist_and_duration_play_the_same_track() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    model.catalog.page = Page::Service("hitmo");
    model.catalog.tracks = songs();
    model.catalog.tracks[1].artist = "  Луна  ".into();
    model.catalog.tracks[1].duration_ms = 188_000;

    for label in ["Вторая", "Луна", "3:08"] {
        assert!(matches!(
            press(&renderer, &model, label),
            Msg::Player(Player::Play(1))
        ));
    }
}

#[tokio::test]
async fn clicking_the_artist_heading_searches_across_services() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    let artist = item(CatalogKind::Artist, "42", "Луна", "Поп");
    for page in [Page::Artist("Луна".into()), Page::Browse("hitmo", artist)] {
        model.catalog.page = page;
        model.catalog.query = "черновик".into();
        model.catalog.search_kind = Some(CatalogKind::Album);
        let action = press(&renderer, &model, "Луна");
        let _ = model.update(action);
        assert!(model.dialog.is_none());
        assert_eq!(model.catalog.query, "Луна");
        assert_eq!(model.catalog.search_kind, None);
        assert!(model.catalog.target() == &Page::Search("Луна".into()));
        assert!(model.catalog.request.is_some());
    }
}

#[cfg(feature = "hitmo")]
#[tokio::test]
async fn back_and_refresh_keep_the_service_page_with_an_unsent_query() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    let service = Page::Service("hitmo");
    let album = item(CatalogKind::Album, "12", "Проводник", "Джизус");
    model.catalog.page = Page::Browse("hitmo", album);
    model.catalog.parents.push(service.clone());
    model.catalog.query = "черновик".into();
    for symbol in [glyph::ARROW_LEFT, glyph::REFRESH] {
        let action = press(&renderer, &model, &symbol.to_string());
        let _ = model.update(action);
        assert!(model.catalog.pending_page.as_ref() == Some(&service));
        let _ = model.update(Msg::ShowLoading(model.catalog.generation));
        assert_eq!(model.catalog.query, "черновик");
    }
}

#[tokio::test]
async fn album_header_targets_all_songs_and_prefills_the_playlist_name() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    let album = item(CatalogKind::Album, "12", "Проводник", "Джизус");
    model.catalog.page = Page::Browse("hitmo", album);
    model.catalog.tracks = songs();
    let action = |model: &Model, icon: char| press(&renderer, model, &icon.to_string());
    assert!(matches!(
        action(&model, icons::PLAYLIST_PLUS),
        Msg::Dialog(Some(Dialog::AddAlbum))
    ));
    assert!(matches!(
        action(&model, glyph::DOWNLOAD),
        Msg::Transfer(Transfer::Queue(None))
    ));
    assert!(matches!(
        action(&model, icons::PLAY),
        Msg::Player(Player::Play(0))
    ));
    let append = action(&model, glyph::PLUS);
    assert!(matches!(append, Msg::Player(Player::AppendAlbum)));
    let _ = model.update(append);
    assert_eq!(model.player.queue.tracks, model.catalog.tracks);
    let save = action(&model, glyph::SAVE);
    assert!(matches!(save, Msg::Dialog(Some(Dialog::CopyPlaylist))));
    let _ = model.update(save);
    assert_eq!(model.playlist_name, "Проводник");
}

#[tokio::test]
async fn artist_switches_between_tracks_and_clickable_releases() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    let artist = item(CatalogKind::Artist, "4443713", "Джизус", "");
    let album = item(CatalogKind::Album, "12", "Проводник", "2024");
    model.catalog.page = Page::Browse("hitmo", artist);
    model.catalog.items.push(("hitmo", album.clone()));
    model.catalog.tracks = songs();
    #[cfg(feature = "hitmo")]
    assert!(matches!(
        press(&renderer, &model, model.config.language.download_artist()),
        Msg::Transfer(Transfer::Collect)
    ));
    let tracks = press(&renderer, &model, "Треки  2");
    assert!(matches!(tracks, Msg::ShowTracks(true)));
    let _ = model.update(tracks);
    assert!(matches!(
        press(&renderer, &model, "Вторая"),
        Msg::Player(Player::Play(1))
    ));
    let releases = press(&renderer, &model, "Альбомы  1");
    assert!(matches!(releases, Msg::ShowTracks(false)));
    let _ = model.update(releases);
    let navigate = press(&renderer, &model, &album.title);
    let _ = model.update(navigate);
    assert!(model.catalog.pending_page == Some(Page::Browse("hitmo", album)));
}

#[cfg(feature = "youtube")]
#[tokio::test]
async fn clicking_a_provider_badge_opens_the_corresponding_release() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    let album = item(CatalogKind::Album, "12", "Альбом", "2024");
    model.catalog.items.push(("youtube", album.clone()));
    let action = press(&renderer, &model, "YouTube");
    assert!(matches!(
        action,
        Msg::Navigate(Page::Browse("youtube", selected)) if selected == album
    ));
}

#[tokio::test]
async fn matching_artist_names_navigate_to_the_selected_service_and_identifier() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    let first = item(CatalogKind::Artist, "4443713", "Джизус", "Первый");
    let second = item(
        CatalogKind::Artist,
        "UCeBKIifh6MrfEEG2aS2okjA",
        "Джизус",
        "Второй",
    );
    model.catalog.page = Page::Search(SearchQuery {
        text: first.title.clone(),
        scope: Scope {
            kind: Some(CatalogKind::Artist),
            provider: None,
        },
    });
    model.catalog.items = vec![("hitmo", first), ("youtube", second.clone())];
    let navigate = press(&renderer, &model, &second.subtitle);
    assert!(matches!(
        navigate,
        Msg::Navigate(Page::Browse("youtube", selected)) if selected == second
    ));
}
