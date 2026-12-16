use super::*;
use iced::widget::{button, button::Status};

pub(in crate::app::ui) fn control(
    symbol: impl Into<icons::Symbol>,
    message: impl Into<Option<Msg>>,
    active: bool,
) -> View<'static> {
    let symbol = symbol.into();
    let play = symbol.is_transport_toggle();
    icons::square(symbol, 44.0, 36.0)
        .on_press_maybe(message.into())
        .build()
        .style(move |theme, status| {
            if play {
                play_style(status)
            } else {
                uikit::button::tab(active)(theme, status)
            }
        })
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
