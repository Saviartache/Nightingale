use super::*;
use crate::app::equalizer::Action as Eq;
use uikit::widgets::column;

#[cfg(all(test, feature = "desktop-test"))]
#[path = "../../../../tests/app/mini_toolbar.rs"]
mod tests;

pub(super) fn view(model: &Model) -> View<'static> {
    let lang = model.config.language;
    let eq = model.config.equalizer;
    let bands = equalizer::bands(model);
    let gain = bands.level;
    let mode = if eq.automatic() {
        lang.auto()
    } else {
        lang.preamp_short()
    };
    let strips = bands.compact(
        equalizer::frequencies(lang, eq),
        mode,
        eq.automatic(),
        Msg::Equalizer(Eq::Auto(!eq.automatic())),
    );
    column![toolbar(model, gain), strips]
        .width(Fill)
        .height(Fill)
        .padding(gap::XS)
        .spacing(gap::XS)
        .into()
}

fn toolbar(model: &Model, gain: i8) -> View<'static> {
    let eq = model.config.equalizer;
    let lang = model.config.language;
    let label = if eq.enabled { lang.on() } else { lang.off() };
    let level = model
        .equalizer_focus
        .map(|index| eq.curve().gains.get(index).copied().unwrap_or(gain));
    equalizer::bar(lang, eq, label).height(CONTROL).compact(
        level,
        lang.speed(),
        [50, 75, 100, 125, 150, 175, 200],
        model.player.speed,
        |speed| Msg::Player(Player::Speed(speed)),
    )
}
