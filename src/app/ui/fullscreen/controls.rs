use super::*;
use iced::widget::{button, button::Status};

pub(super) fn tab(
    symbol: char,
    title: &'static str,
    active: bool,
    action: Action,
    compact: bool,
) -> View<'static> {
    if compact {
        return button(container(text(title).size(size::LEAD)).center_y(30))
            .padding([0.0, gap::SM])
            .style(move |_, status| surface(status, active, true))
            .on_press(Msg::Screen(action))
            .into();
    }
    let label = row![icon(symbol).size(22), text(title).size(size::TITLE)]
        .align_y(Center)
        .spacing(gap::SM);
    button(container(label).center_y(40))
        .padding([0.0, gap::LG])
        .style(move |_, status| surface(status, active, true))
        .on_press(Msg::Screen(action))
        .into()
}

pub(in crate::app::ui) fn control(
    symbol: char,
    message: Msg,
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
    let icon = icon(symbol).size(size).line_height(1.0);
    button(container(icon).center(side))
        .padding(0)
        .style(move |_, status| surface(status, active.unwrap_or_default(), play))
        .on_press(message)
        .into()
}

fn surface(status: Status, active: bool, solid: bool) -> button::Style {
    let hover = match status {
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
