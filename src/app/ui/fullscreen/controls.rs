use super::*;
use iced::widget::{button, button::Status};

fn icon_button(symbol: char, side: u32, size: u32) -> button::Button<'static, Msg> {
    let glyph = icon(symbol).size(size).line_height(1.0);
    button(container(glyph).center(side)).padding(0)
}

pub(super) fn tab(symbol: char, active: bool, action: Action, compact: bool) -> View<'static> {
    let (side, size) = if compact { (30, 24) } else { (40, 30) };
    icon_button(symbol, side, size)
        .style(move |_, status| surface(status, active, true))
        .on_press(Msg::Screen(action))
        .into()
}

pub(in crate::app::ui) fn control(
    symbol: char,
    message: impl Into<Option<Msg>>,
    active: Option<bool>,
) -> View<'static> {
    let play = matches!(symbol, icons::PLAY | icons::PAUSE);
    let (side, size) = if play {
        (60, 48)
    } else if active.is_some() {
        (42, 30)
    } else {
        (46, 40)
    };
    icon_button(symbol, side, size)
        .style(move |_, status| surface(status, active.unwrap_or_default(), play))
        .on_press_maybe(message.into())
        .into()
}

fn surface(status: Status, active: bool, solid: bool) -> button::Style {
    let hover = match status {
        Status::Disabled => {
            return button::Style {
                text_color: with_alpha(Color::WHITE, uikit::tokens::state::DISABLED),
                ..Default::default()
            };
        }
        Status::Pressed => 0.22,
        Status::Hovered => 0.14,
        _ => 0.0,
    };
    let (text_color, background) = match (active, solid) {
        (true, true) => (NIGHT, with_alpha(Color::WHITE, 1.0 - hover * 0.65)),
        (true, false) => (color!(0xb3b6ff), with_alpha(color!(0x8587ff), 0.2 + hover)),
        (false, true) => (Color::WHITE, with_alpha(Color::WHITE, 0.1 + hover)),
        (false, false) => (Color::WHITE, with_alpha(Color::WHITE, hover)),
    };
    button::Style {
        text_color,
        background: Some(background.into()),
        border: iced::border::rounded(40),
        ..Default::default()
    }
}
