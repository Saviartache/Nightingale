use super::super::buttons::{AREA, click, model, renderer};
use super::{Msg, Player, Scale, icons, volume};
use crate::app::{Model, Page, chrome, equalizer::Action, ui};
use crate::core::equalizer::Preset;
use uikit::font::glyph;
use uikit::mouse::Button;

#[tokio::test]
async fn speaker_clicks_distinguish_mute_from_equalizer_in_both_states() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    for (value, scale, glyph) in [
        (0.5, Scale::Regular, icons::VOLUME_HIGH),
        (0.0, Scale::Regular, icons::VOLUME_OFF),
        (0.5, Scale::Large, icons::VOLUME_HIGH),
        (0.0, Scale::Large, icons::VOLUME_OFF),
    ] {
        model.config.volume = value;
        let press = |button| click(&renderer, volume(&model, scale), &glyph.to_string(), button).1;
        assert!(matches!(
            press(Button::Right).as_slice(),
            [Msg::Equalizer(Action::Toggle)]
        ));
        assert!(matches!(
            press(Button::Left).as_slice(),
            [Msg::Player(Player::Mute)]
        ));
        assert!(press(Button::Middle).is_empty());
    }
}

#[tokio::test]
async fn equalizer_keeps_player_interactive_and_intercepts_catalog_clicks() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    let window = chrome::Window::default();
    let press = |model: &mut Model, label: &str, button| {
        let (point, messages) = click(&renderer, ui::view(model, &window), label, button);
        for message in messages {
            let _ = model.update(message);
        }
        point
    };
    let on = icons::VOLUME_HIGH.to_string();
    let off = icons::VOLUME_OFF.to_string();
    let speaker = press(&mut model, &on, Button::Right);
    assert!(model.equalizer_focus.is_some());
    let bass = press(&mut model, "31", Button::Left);
    let mid = press(&mut model, "500", Button::Left);
    assert!(bass.x > AREA.width / 2.0, "31 Hz at {bass:?}");
    assert!(bass.x < mid.x && mid.y < speaker.y);
    model.config.equalizer.select(Preset::Rock);
    press(&mut model, &glyph::UNDO.to_string(), Button::Left);
    assert_eq!(model.config.equalizer.preset, Preset::Flat);
    assert!(model.equalizer_focus.is_some());
    assert_eq!(press(&mut model, &on, Button::Left), speaker);
    assert_eq!(model.config.volume, 0.0);
    assert!(model.equalizer_focus.is_some());
    press(&mut model, &off, Button::Right);
    assert!(model.equalizer_focus.is_none());
    press(&mut model, &off, Button::Right);
    assert!(model.equalizer_focus.is_some());
    press(&mut model, &icons::STAR.to_string(), Button::Left);
    assert!(model.equalizer_focus.is_none());
    assert!(matches!(model.catalog.page, Page::Home));
    assert!(model.catalog.pending_page.is_none());
}
