use super::{Dialog, Model, Msg, Page, Player, Track, glyph, icons, view};
use crate::app::catalog::{Filter, Sort};
use crate::app::service_order::tests::EXTERNAL;
use crate::app::ui::buttons::{click, model, renderer};
use uikit::mouse::Button;

#[tokio::test]
async fn home_can_refresh_or_open_the_local_catalog() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    model.catalog.page = Page::Home;
    model.catalog.show_loading = false;
    let press = |label: &str| click(&renderer, view(&model), label, Button::Left).1;
    assert!(matches!(
        press("Все треки").as_slice(),
        [Msg::Navigate(Page::AllTracks)]
    ));
    assert!(matches!(
        press(&glyph::REFRESH.to_string()).as_slice(),
        [Msg::Refresh]
    ));
}

#[cfg(any(feature = "soundcloud", feature = "spotify"))]
async fn assert_native_playback(model: &mut Model, service: &'static str, link: &str) {
    let renderer = renderer().await;
    model.catalog.page = Page::Service(service);
    model.catalog.show_loading = false;
    let track = model.providers.track_link(link).unwrap();
    assert_eq!(track.provider, service);
    assert!(model.providers.can_stream(&track));
    assert!(!model.can_download(&track));
    model.catalog.tracks = vec![track.clone()];
    let (_, mut messages) = click(
        &renderer,
        view(model),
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

#[cfg(feature = "soundcloud")]
#[tokio::test]
async fn soundcloud_plays_in_the_native_queue_without_opening_a_link() {
    let (_temp, mut model) = model();
    assert_native_playback(
        &mut model,
        "soundcloud",
        "https://soundcloud.com/ocsradio/episode04",
    )
    .await;
}

#[tokio::test]
async fn mixed_lists_link_out_and_play_the_first_playable_track() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    model.providers.register(EXTERNAL).unwrap();
    model.catalog.page = Page::Service(EXTERNAL.0);
    model.catalog.show_loading = false;
    let (_, messages) = click(
        &renderer,
        view(&model),
        &glyph::LINK.to_string(),
        Button::Left,
    );
    assert!(matches!(
        messages.as_slice(),
        [Msg::Dialog(Some(Dialog::Link))]
    ));
    model.catalog.page = Page::Home;
    model.catalog.tracks = vec![
        Track {
            id: "links:saved".into(),
            provider: EXTERNAL.0.into(),
            source_id: "saved".into(),
            ..Track::default()
        },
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
fn spotify() -> (tempfile::TempDir, Model) {
    let (temp, mut model) = model();
    let (provider, confirm) = crate::plugins::providers::SpotifyProvider::with_test_login();
    model.providers = Default::default();
    model.providers.register(provider).unwrap();
    model
        .providers
        .apply_disabled(&model.config.disabled_providers);
    confirm();
    let _ = model.update(Msg::Provider("spotify", true));
    (temp, model)
}

#[cfg(feature = "spotify")]
#[tokio::test]
async fn signed_in_spotify_starts_playback_from_the_native_catalog() {
    use crate::app::account::Action;

    let (_temp, mut model) = spotify();
    assert_native_playback(
        &mut model,
        "spotify",
        "https://open.spotify.com/track/1301WleyT98MSxVHPZCA6M",
    )
    .await;
    let track = model.player.queue.current().unwrap().clone();
    let _ = model.update(Msg::Account(Action::SignOut("spotify")));
    assert!(!model.player.starting());
    assert_eq!(model.player.queue.current(), Some(&track));
    assert!(!model.providers.can_stream(&track));
}

#[cfg(feature = "spotify")]
#[tokio::test]
async fn old_spotify_bookmarks_open_collections_inside_the_app_unless_attached() {
    let renderer = renderer().await;
    let (_temp, mut model) = spotify();
    model.catalog.page = Page::Home;
    model.catalog.show_loading = false;
    let id = "1301WleyT98MSxVHPZCA6M";
    for (kind, icon) in [("album", icons::ALBUM), ("playlist", icons::PLAYLIST_MUSIC)] {
        let track = Track {
            id: format!("spotify:{kind}:{id}"),
            provider: "spotify".into(),
            source_id: format!("{kind}:{id}"),
            ..Track::default()
        };
        assert!(!model.providers.can_stream(&track));
        model.catalog.tracks = vec![track];
        let _ = model.update(Msg::Player(Player::Append(0)));
        assert!(model.player.queue.tracks.is_empty());
        let (_, actions) = click(&renderer, view(&model), &icon.to_string(), Button::Left);
        let link = format!("https://open.spotify.com/{kind}/{id}");
        let expected = Page::from_link(&model.providers, &link).unwrap();
        assert!(matches!(actions.as_slice(), [Msg::Navigate(page)] if *page == expected));
        model.catalog.tracks[0].local_path = Some("music/own-copy.mp3".into());
        let (_, actions) = click(
            &renderer,
            view(&model),
            &icons::PLAY.to_string(),
            Button::Left,
        );
        assert!(matches!(actions.as_slice(), [Msg::Player(Player::Play(0))]));
    }
}

#[tokio::test]
async fn playlist_toolbar_plays_the_first_visible_track_and_can_reset_empty_results() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    model.catalog.page = Page::Playlist(1, "mix".into());
    model.catalog.tracks = ["Январь", "Ночь", "Август"]
        .map(|title| Track {
            title: title.into(),
            provider: "local".into(),
            local_path: Some(format!("music/{title}.mp3")),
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
