mod bands;
mod presets;

#[cfg(all(test, feature = "desktop-test"))]
#[path = "../../../../tests/app/equalizer_toolbar.rs"]
mod tests;

use super::*;
use crate::app::equalizer::Action;
use crate::core::equalizer::{Equalizer, Preset};
use iced::widget::{Stack, column, mouse_area, opaque};
pub(super) use presets::selector;
use uikit::widgets::Toggle;

const WIDTH: f32 = 528.0;
const HEIGHT: f32 = 212.0;
const CONTROL: f32 = 28.0;

pub(super) fn overlay<'a>(model: &Model, content: impl Into<View<'a>>) -> View<'a> {
    // Keep the scrollable in the same widget tree when the panel opens or closes.
    let layers = Stack::with_capacity(2).push(content);
    let Some(focus) = model.equalizer_focus else {
        return layers.into();
    };
    let panel = container(controls(model, focus))
        .width(WIDTH)
        .height(HEIGHT)
        .padding(gap::MD)
        .style(|theme| {
            let mut style = uikit::container::card(theme);
            style.shadow.blur_radius = gap::LG;
            style
        });
    let layer = container(opaque(panel))
        .align_right(Fill)
        .align_bottom(Fill);
    layers.push(dismiss_on_press(layer)).into()
}

fn dismiss_on_press(content: impl Into<View<'static>>) -> View<'static> {
    mouse_area(content)
        .on_press(Msg::Equalizer(Action::Toggle))
        .on_right_press(Msg::Equalizer(Action::Toggle))
        .into()
}

pub(super) fn backdrop<'a>(model: &Model, content: View<'a>) -> View<'a> {
    let mut layers = Stack::with_capacity(2).push(content);
    if model.equalizer_focus.is_some() {
        layers = layers.push(dismiss_on_press(Space::new().width(Fill).height(Fill)));
    }
    layers.into()
}

fn controls(model: &Model, focus: usize) -> View<'static> {
    let eq = model.config.equalizer;
    let lang = model.config.language;
    column![
        toolbar(lang, eq),
        bands::view(lang, eq, focus, model.native.sample_rate()),
    ]
    .spacing(gap::SM)
    .height(Fill)
    .into()
}

fn toolbar(lang: Language, eq: Equalizer) -> View<'static> {
    let power = Toggle::new(eq.enabled)
        .label(lang.equalizer())
        .on_toggle(|_| Msg::Equalizer(Action::Bypass));
    let auto = Toggle::new(eq.automatic())
        .label(lang.auto_level())
        .on_toggle(|auto| Msg::Equalizer(Action::Auto(auto)));
    row![
        power,
        presets::picker(lang, eq.preset),
        button(glyph::UNDO, Action::Select(Preset::Flat)),
        auto,
        button(glyph::CLOSE, Action::Toggle),
    ]
    .align_y(Center)
    .spacing(gap::SM)
    .into()
}

fn button(symbol: char, action: Action) -> View<'static> {
    icons::square(symbol, CONTROL, icons::COMPACT)
        .on_press(Msg::Equalizer(action))
        .build()
        .style(uikit::button::tab(false))
        .into()
}
