use super::*;
use iced::widget::{button, button::Status};

pub(in crate::app::ui) fn control(
    symbol: char,
    message: impl Into<Option<Msg>>,
    active: bool,
) -> View<'static> {
    let (side, size, play) = match symbol {
        icons::PLAY | icons::PAUSE => (52, 44, true),
        icons::SKIP_PREVIOUS | icons::SKIP_NEXT => (44, 38, false),
        _ => (40, 30, false),
    };
    let glyph = icon(symbol).size(size).line_height(1.0);
    button(container(glyph).center(side))
        .padding(0)
        .style(move |theme, status| {
            if play {
                play_style(status)
            } else {
                uikit::button::tab(active)(theme, status)
            }
        })
        .on_press_maybe(message.into())
        .into()
}

fn play_style(status: Status) -> button::Style {
    let opacity = match status {
        Status::Active => 1.0,
        Status::Hovered => 0.9,
        Status::Pressed => 0.8,
        Status::Disabled => uikit::tokens::state::DISABLED,
    };
    button::Style {
        text_color: NIGHT,
        background: Some(with_alpha(Color::WHITE, opacity).into()),
        border: iced::border::rounded(radius::CONTROL),
        ..Default::default()
    }
}
