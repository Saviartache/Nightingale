use super::{Dialog, Model, Msg, Page, Player, Track, glyph, icons, view};
use crate::app::catalog::{Filter, Sort};
use crate::app::ui::buttons::{click, model, renderer};
use iced::mouse::Button;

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
