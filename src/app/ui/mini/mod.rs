mod badge;
mod bands;
mod fold;
mod header;
mod queue;

use super::*;
use crate::app::chrome::{Panels, Window};
use crate::app::mini::Action;
use crate::platform::MediaKey;
use crate::platform::desktop::{MINI_EQ, MINI_HEAD, SUPER_MINI_SIZE};
use iced::widget::{column, mouse_area};
use uikit::Sizable;
use uikit::tokens::{hairline, surface};
use uikit::widgets::{Grain, Slider};
use uikit::window::frame;

const CONTROL: f32 = 26.0;

pub(super) fn pill_radius() -> f32 {
    if cfg!(windows) {
        0.0
    } else {
        SUPER_MINI_SIZE.height / 2.0
    }
}

fn compact_fraction(height: f32) -> f32 {
    ((MINI_HEAD - height) / (MINI_HEAD - SUPER_MINI_SIZE.height)).clamp(0.0, 1.0)
}

pub(super) fn compact_radius(height: f32) -> f32 {
    frame::RADIUS + (pill_radius() - frame::RADIUS) * compact_fraction(height)
}

fn surface(theme: &iced::Theme) -> iced::Color {
    let palette = theme.palette();
    uikit::color::mix(palette.background, palette.text, surface::L3)
}

fn player_background(content: View<'_>) -> Grain<'_, Msg> {
    let panel = Grain::new(content).background(surface);
    if cfg!(windows) {
        panel.intensity(0.02)
    } else {
        panel
    }
}

pub(super) fn view<'a>(model: &'a Model, window: &Window) -> View<'a> {
    let panels = &window.panels;
    let compact = window.compact_height();
    if compact.is_none() && panels.super_mini() {
        return player_background(header::compact(model, panels, SUPER_MINI_SIZE.height))
            .radius(pill_radius())
            .w(Fill)
            .h(Fill)
            .into();
    }
    let mut heights = panels.heights();
    if let Some(height) = compact {
        let remaining = (height - MINI_HEAD).max(0.0);
        heights.bands = heights.bands.min(remaining);
        heights.queue = (remaining - heights.bands).min(heights.queue);
    }
    let corners = if heights.bands > 0.0 || heights.queue > 0.0 {
        iced::border::top(frame::RADIUS)
    } else {
        iced::border::Radius::new(compact.map_or(frame::RADIUS, compact_radius))
    };
    let player = if let Some(height) = compact.filter(|h| *h < MINI_HEAD) {
        header::compact(model, panels, height)
    } else {
        column![
            header::view(model, window.alt_pressed),
            controls(model, panels)
        ]
        .height(MINI_HEAD)
        .width(Fill)
        .into()
    };
    let player = player_background(player).radius(corners);
    let (fold_bands, fold_queue) = panels.folding_panels();
    let fold_bands = fold_bands || compact.is_some() && panels.bands;
    let fold_queue = fold_queue || compact.is_some() && panels.queue;
    let eq = fold::panel(fold_bands, heights.bands, MINI_EQ, heights.queue, || {
        column![divider(), bands::view(model)]
            .height(MINI_EQ)
            .width(Fill)
            .into()
    });
    let queue = fold::panel(fold_queue, heights.queue, panels.queue_height, 0.0, || {
        queue::view(model)
    });
    // Keep the queue's tree slot and scroll position when the equalizer is hidden.
    Column::from_vec(vec![player.into(), eq, queue])
        .height(Fill)
        .width(Fill)
        .into()
}

fn divider() -> View<'static> {
    container(Space::new().height(hairline::W).width(Fill))
        .style(|theme: &iced::Theme| {
            container::Style::default().background(hairline::soft(&theme.palette()))
        })
        .into()
}

fn button(
    symbol: impl Into<icons::Symbol>,
    action: impl Into<Option<Msg>>,
    active: bool,
) -> View<'static> {
    icons::square(symbol, CONTROL, icons::COMPACT)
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
        button(icons::QUEUE, Msg::MiniAction(Action::Queue), panels.queue),
        button(glyph::SLIDERS, Msg::MiniAction(Action::Bands), panels.bands),
        button(icons::ARROW_EXPAND, Msg::Mini, false),
    ];
    let playback = player::transport(
        model,
        |symbol, msg, active| {
            let mode = !symbol.is_transport_toggle() && active == Some(true);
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
            .w(48.0)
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
    .padding([0.0, gap::XS])
    .into()
}
