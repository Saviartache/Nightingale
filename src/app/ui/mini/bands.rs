use super::*;
use crate::app::equalizer::Action as Eq;
use uikit::widget::column;

#[cfg(all(test, feature = "desktop-test"))]
#[path = "../../../../tests/app/mini_toolbar.rs"]
mod tests;

#[derive(Clone, Copy, PartialEq, Eq)]
struct Speed(u16, Language);

impl std::fmt::Display for Speed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {}×", self.1.speed(), f32::from(self.0) / 100.0)
    }
}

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
    let power = Button::new(text(if eq.enabled { lang.on() } else { lang.off() }).size(size::BODY))
        .tab(eq.enabled)
        .padding([0.0, gap::XS])
        .height(CONTROL)
        .on_press(Msg::Equalizer(Eq::Bypass));
    let speeds = [50, 75, 100, 125, 150, 175, 200].map(|speed| Speed(speed, lang));
    let speed = Select::new(speeds, Some(Speed(model.player.speed, lang)), |speed| {
        Msg::Player(Player::Speed(speed.0))
    });
    let preset = equalizer::selector(lang, eq.preset);
    let level = model.equalizer_focus.map(|index| {
        let value = eq.curve().gains.get(index).copied().unwrap_or(gain);
        text(format!("{value:+}")).size(size::BODY)
    });
    row![
        power,
        container(level.unwrap_or_else(|| text(""))).width(Fill),
        speed.toolbar(CONTROL),
        preset.toolbar(CONTROL),
    ]
    .align_y(Center)
    .spacing(gap::XS)
    .into()
}
