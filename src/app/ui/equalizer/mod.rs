#[cfg(all(test, feature = "desktop-test"))]
#[path = "../../../../tests/app/equalizer_toolbar.rs"]
mod tests;

use super::*;
use crate::app::equalizer::Action;
use crate::core::equalizer::{Equalizer, FREQUENCIES, LIMIT, Preset};
use uikit::widgets::media::{Bands, EqualizerBar};
use uikit::widgets::{DialogFrame, Toggle, column};

const WIDTH: f32 = 528.0;
const HEIGHT: f32 = 212.0 + uikit::window::HEADER_HEIGHT;
const CONTROL: f32 = 28.0;

pub(super) fn overlay<'a>(model: &Model, content: impl Into<View<'a>>) -> View<'a> {
    let title = model.config.language.equalizer();
    uikit::widgets::overlay::floating(
        content,
        model.equalizer_focus.map(|_| controls(model)),
        uikit::Size::new(WIDTH, HEIGHT),
        DialogFrame::new(title, Msg::Equalizer(Action::Toggle)),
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

pub(super) fn bar(
    lang: Language,
    eq: Equalizer,
    label: &'static str,
) -> EqualizerBar<'static, MenuItem<Preset>, Msg> {
    let presets = Select::keyed(
        Preset::ALL.map(|preset| (preset, preset.label(lang))),
        Some(eq.preset),
        |preset| Msg::Equalizer(Action::Select(preset)),
    );
    EqualizerBar::new(label, eq.enabled, Msg::Equalizer(Action::Bypass), presets)
}

fn toolbar(lang: Language, eq: Equalizer) -> View<'static> {
    let auto = Toggle::new(eq.automatic())
        .label(lang.auto_level())
        .on_toggle(|auto| Msg::Equalizer(Action::Auto(auto)));
    bar(lang, eq, lang.enabled()).height(CONTROL).controls(
        [false, true].map(|next| Msg::Equalizer(Action::Cycle(next))),
        Msg::Equalizer(Action::Select(Preset::Flat)),
        auto,
        None,
    )
}
