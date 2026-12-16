mod presets;

#[cfg(all(test, feature = "desktop-test"))]
#[path = "../../../../tests/app/equalizer_toolbar.rs"]
mod tests;

use super::*;
use crate::app::equalizer::Action;
use crate::core::equalizer::{Equalizer, FREQUENCIES, LIMIT, Preset};
pub(super) use presets::selector;
use uikit::widget::column;
use uikit::widgets::Toggle;
use uikit::widgets::icons::compact_tool;
use uikit::widgets::media::Bands;

const WIDTH: f32 = 528.0;
const HEIGHT: f32 = 212.0;
const CONTROL: f32 = 28.0;

pub(super) fn overlay<'a>(model: &Model, content: impl Into<View<'a>>) -> View<'a> {
    uikit::widgets::overlay::floating(
        content,
        model.equalizer_focus.map(|_| controls(model)),
        uikit::Size::new(WIDTH, HEIGHT),
        Msg::Equalizer(Action::Toggle),
    )
}

pub(super) fn backdrop<'a>(model: &Model, content: View<'a>) -> View<'a> {
    let dismiss = model
        .equalizer_focus
        .map(|_| Msg::Equalizer(Action::Toggle));
    uikit::widgets::overlay::backdrop(content, dismiss)
}

pub(super) fn bands(model: &Model) -> Bands<'static, impl Fn(usize, i8) -> Msg + Copy + use<>> {
    let eq = model.config.equalizer;
    Bands {
        limit: LIMIT,
        enabled: eq.enabled,
        focus: model.equalizer_focus,
        level: eq.curve().level(model.native.sample_rate()),
        unit: model.config.language.decibels(),
        on_change: |index, gain| Msg::Equalizer(Action::Gain(index, gain)),
    }
}

pub(super) fn frequencies(
    lang: Language,
    eq: Equalizer,
) -> impl ExactSizeIterator<Item = (String, i8)> {
    FREQUENCIES
        .into_iter()
        .map(move |hz| lang.frequency(hz))
        .zip(eq.curve().gains)
}

fn controls(model: &Model) -> View<'static> {
    let eq = model.config.equalizer;
    let lang = model.config.language;
    column![
        toolbar(lang, eq),
        bands(model).view(frequencies(lang, eq), lang.gain(), lang.hertz()),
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
        compact_tool(
            glyph::UNDO,
            CONTROL,
            Msg::Equalizer(Action::Select(Preset::Flat))
        ),
        auto,
        compact_tool(glyph::CLOSE, CONTROL, Msg::Equalizer(Action::Toggle)),
    ]
    .align_y(Center)
    .spacing(gap::SM)
    .into()
}
