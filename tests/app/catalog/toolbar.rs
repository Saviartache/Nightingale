use super::{Dialog, Model, Msg, Page, Player, Track, glyph, icons, view};
use crate::app::catalog::{Filter, Sort};
use crate::app::ui::buttons::{click, model, renderer};
use iced::mouse::Button;

#[cfg(feature = "soundcloud")]
#[tokio::test]
async fn soundcloud_plays_in_the_native_queue_without_opening_a_link() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    model.catalog.page = Page::Service("soundcloud");
    model.catalog.show_loading = false;
    let track = model
        .providers
        .track_link("https://soundcloud.com/ocsradio/episode04")
        .unwrap();
    assert!(model.providers.can_stream(&track));
    assert!(!model.can_download(&track));
    model.catalog.tracks = vec![track.clone()];
    let (_, mut messages) = click(
        &renderer,
        view(&model),
        &icons::PLAY.to_string(),
        Button::Left,
    );
    assert!(matches!(
        messages.as_slice(),
        [Msg::Player(Player::Play(0))]
    ));
    let _ = model.update(messages.pop().unwrap());
    assert_eq!(model.player.queue.current(), Some(&track));
    assert!(model.player.starting());
}

#[cfg(feature = "spotify")]
#[tokio::test]
async fn mixed_lists_link_out_and_play_the_first_playable_track() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    model.catalog.page = Page::Home;
    model.catalog.show_loading = false;
    model.catalog.tracks = vec![
        model
            .providers
            .track_link("https://open.spotify.com/track/1301WleyT98MSxVHPZCA6M")
            .unwrap(),
        Track {
            local_path: Some("music/file.mp3".into()),
            ..Track::default()
        },
    ];
    let press = |label: &str| click(&renderer, view(&model), label, Button::Left).1;
    assert!(matches!(
        press(&glyph::EXTERNAL_LINK.to_string()).as_slice(),
        [Msg::Library(super::Library::OriginalAt(0))]
    ));
    assert!(matches!(
        press(&icons::PLAY.to_string()).as_slice(),
        [Msg::Player(Player::Play(1))]
    ));
}

#[cfg(feature = "spotify")]
#[tokio::test]
async fn spotify_search_button_only_dispatches_a_user_action() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    model.catalog.page = Page::Service("spotify");
    model.catalog.show_loading = false;
    let press = |label| click(&renderer, view(&model), label, Button::Left).1;
    assert!(matches!(
        press("Искать в Spotify").as_slice(),
        [Msg::Library(super::Library::ServiceSearch("spotify"))]
    ));
    assert!(matches!(
        press(&glyph::LINK.to_string()).as_slice(),
        [Msg::Dialog(Some(Dialog::Link))]
    ));
}

#[tokio::test]
async fn playlist_toolbar_plays_the_first_visible_track_and_can_reset_empty_results() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    model.catalog.page = Page::Playlist(1, "mix".into());
    model.catalog.tracks = ["Январь", "Ночь", "Август"]
        .map(|title| Track {
            title: title.into(),
            ..Track::default()
        })
        .into();
    let press = |model: &Model, label: &str| click(&renderer, view(model), label, Button::Left).1;
    assert!(matches!(
        press(&model, "Смарт-плейлист").as_slice(),
        [Msg::Dialog(Some(Dialog::SmartPlaylist))]
    ));
    assert!(matches!(
        press(&model, "Все исполнители").as_slice(),
        [Msg::Filter(Filter::OpenArtists)]
    ));
    let _ = model.update(Msg::Filter(Filter::Sort(Sort::Title)));
    assert!(matches!(
        press(&model, &icons::PLAY.to_string()).as_slice(),
        [Msg::Player(Player::Play(2))]
    ));
    let _ = model.update(Msg::Filter(Filter::Query("missing".into())));
    assert!(matches!(
        press(&model, &glyph::CLOSE.to_string()).as_slice(),
        [Msg::Filter(Filter::Reset)]
    ));
}
