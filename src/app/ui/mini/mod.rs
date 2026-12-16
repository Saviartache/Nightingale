mod badge;
mod bands;
mod header;
mod queue;

use super::*;
use crate::app::chrome::{Panels, Window};
use crate::app::mini::Action;
use crate::platform::MediaKey;
use crate::platform::desktop::{MINI_EQ, MINI_HEAD, SUPER_MINI_SIZE};
pub(super) use header::COVER;
use uikit::Sizable;
use uikit::tokens::surface;
use uikit::widget::column;
use uikit::widgets::media::{COMPACT_SIDE as CONTROL, compact as button};
use uikit::widgets::{Fold, Grain, SplitBadge, divider};
use uikit::window::frame;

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

fn surface(theme: &uikit::Theme) -> uikit::Color {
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
        uikit::border::top(frame::RADIUS)
    } else {
        uikit::border::Radius::new(compact.map_or(frame::RADIUS, compact_radius))
    };
    let player = if let Some(height) = compact.filter(|h| *h < MINI_HEAD) {
        header::compact(model, panels, height)
    } else {
        column![header::view(model), controls(model, panels)]
            .height(MINI_HEAD)
            .width(Fill)
            .into()
    };
    let player = player_background(player).radius(corners);
    let (fold_bands, fold_queue) = panels.folding_panels();
    let fold_bands = fold_bands || compact.is_some() && panels.bands;
    let fold_queue = fold_queue || compact.is_some() && panels.queue;
    let eq = panel(fold_bands, heights.bands, MINI_EQ, heights.queue, || {
        column![divider(), bands::view(model)]
            .height(MINI_EQ)
            .width(Fill)
            .into()
    });
    let queue = panel(fold_queue, heights.queue, panels.queue_height, 0.0, || {
        queue::view(model)
    });
    // Keep the queue's tree slot and scroll position when the equalizer is hidden.
    Column::from_vec(vec![player.into(), eq, queue])
        .height(Fill)
        .width(Fill)
        .into()
}

fn panel<'a>(
    folding: bool,
    visible: f32,
    full: f32,
    reserve_below: f32,
    content: impl FnOnce() -> View<'a>,
) -> View<'a> {
    if folding {
        Fold::new(content(), full)
            .h(visible)
            .reserve_below(reserve_below)
            .into()
    } else if visible > 0.0 {
        content()
    } else {
        Space::new().height(0).into()
    }
}

fn controls(model: &Model, panels: &Panels) -> View<'static> {
    let toggles = row![
        button(icons::QUEUE, Msg::MiniAction(Action::Queue), panels.queue),
        button(glyph::SLIDERS, Msg::MiniAction(Action::Bands), panels.bands),
        button(icons::ARROW_EXPAND, Msg::Mini, false),
    ];
    let playback = player::controls(model, Scale::Compact);
    let sound = player::volume(model, Scale::Compact);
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
