mod bands;
mod header;
mod queue;

use super::*;
use crate::app::chrome::Panels;
use crate::app::mini::Action;
use crate::platform::MediaKey;
use crate::platform::desktop::{MINI_EQ, MINI_HEAD};
use iced::widget::{column, mouse_area};
use uikit::Sizable;
use uikit::tokens::{hairline, surface};
use uikit::widgets::Slider;

const CONTROL: f32 = 30.0;

pub(super) fn view<'a>(model: &'a Model, panels: &Panels) -> View<'a> {
    let player = column![header::view(model), controls(model, panels)]
        .height(MINI_HEAD)
        .width(Fill);
    let player = container(player).style(|theme: &iced::Theme| {
        let palette = theme.palette();
        let fill = uikit::color::mix(palette.background, palette.text, surface::L2);
        container::Style::default().background(fill)
    });
    let eq = panels.bands.then(|| {
        column![divider(), bands::view(model)]
            .height(MINI_EQ)
            .width(Fill)
    });
    let queue = panels.queue.then(|| queue::view(model));
    column![player, eq, queue].height(Fill).width(Fill).into()
}

fn divider() -> View<'static> {
    container(Space::new().height(hairline::W).width(Fill))
        .style(|theme: &iced::Theme| {
            container::Style::default().background(hairline::soft(&theme.palette()))
        })
        .into()
}

fn button(symbol: char, action: impl Into<Option<Msg>>, active: bool) -> View<'static> {
    let size = match symbol {
        icons::PLAY | icons::PAUSE => 36.0,
        icons::SKIP_NEXT | icons::SKIP_PREVIOUS => 32.0,
        _ => 26.0,
    };
    let icon = icon(symbol).size(size).line_height(iced::Pixels(CONTROL));
    Button::new(container(icon).center(CONTROL))
        .padding(0)
        .height(CONTROL)
        .on_press_maybe(action.into())
        .build()
        .style(move |theme, status| {
            if active {
                uikit::button::ghost(theme, status)
            } else {
                uikit::button::tab(false)(theme, status)
            }
        })
        .into()
}

fn controls(model: &Model, panels: &Panels) -> View<'static> {
    let toggles = row![
        button(glyph::BARS, Msg::MiniAction(Action::Queue), panels.queue),
        button(glyph::SLIDERS, Msg::MiniAction(Action::Bands), panels.bands),
        button(icons::ARROW_EXPAND, Msg::Mini, false),
    ];
    let playback = player::transport(
        model,
        |symbol, msg, active| {
            let mode = !matches!(symbol, icons::PLAY | icons::PAUSE) && active == Some(true);
            button(symbol, msg, mode)
        },
        gap::XS,
    );
    let volume = model.config.volume;
    let speaker = if volume == 0.0 {
        icons::VOLUME_OFF
    } else {
        icons::VOLUME_HIGH
    };
    let adjust = |v| Msg::Player(Player::Key(MediaKey::Volume(v)));
    let sound = row![
        mouse_area(button(speaker, Msg::Player(Player::Mute), false))
            .on_right_press(Msg::MiniAction(Action::Bands)),
        Slider::new(0.0..=1.0, volume, adjust)
            .step(0.01)
            .compact()
            .w(60.0)
            .h(CONTROL),
    ]
    .align_y(Center);
    row![
        container(toggles).width(Fill),
        playback,
        container(sound).align_right(Fill),
    ]
    .align_y(Center)
    .height(Fill)
    .padding([0.0, gap::SM])
    .into()
}
