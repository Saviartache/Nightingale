use super::*;
use crate::app::equalizer::PREAMP;
use crate::core::equalizer::{FREQUENCIES, LIMIT};
use iced::widget::{column, rule, stack};
use uikit::widgets::{Fader, VerticalSlider};

pub(super) fn view(
    lang: Language,
    eq: Equalizer,
    focus: usize,
    rate: Option<u32>,
) -> View<'static> {
    let curve = eq.curve();
    let strip = |index, name: String, gain| {
        let label = text(name).size(size::LEAD).font(font::MONO);
        let value = if gain == 0 {
            "0".into()
        } else {
            format!("{gain:+}")
        };
        fader(index, gain, focus == index, eq.enabled, label)
            .reading(text(value).size(size::LEAD).font(font::MONO))
    };
    let mut strips = Row::with_capacity(FREQUENCIES.len());
    for (index, hz) in FREQUENCIES.into_iter().enumerate() {
        let label = lang.frequency(hz);
        strips = strips.push(strip(index, label, curve.gains[index]));
    }
    let gain = strip(PREAMP, lang.gain().into(), curve.level(rate));
    let bank = stack![
        container(rule::horizontal(1)).center(Fill),
        strips.width(Fill).height(Fill),
    ];
    row![
        scale(lang),
        bank,
        rule::vertical(1),
        container(gain).width(62)
    ]
    .spacing(gap::XS)
    .height(Fill)
    .into()
}

pub(in crate::app::ui) fn fader(
    index: usize,
    gain: i8,
    focused: bool,
    enabled: bool,
    label: impl Into<View<'static>>,
) -> Fader<'static, i16, Msg> {
    let limit = i16::from(LIMIT);
    let slider = VerticalSlider::new(-limit..=limit, i16::from(gain), move |db| {
        Msg::Equalizer(Action::Gain(index, db as i8))
    })
    .w(24.0)
    .reset_to(0)
    .accented(enabled);
    Fader::new(slider, label)
        .focused(focused)
        .on_right_press(Msg::Equalizer(Action::Gain(index, 0)))
}

fn scale(lang: Language) -> View<'static> {
    let spacer = || Space::new().height(Fill);
    let marker = |label| muted(label).size(size::BODY).font(font::MONO);
    column![
        muted(lang.decibels()),
        column![
            marker("+12"),
            spacer(),
            marker("0"),
            spacer(),
            marker("-12")
        ]
        .align_x(Center)
        .height(Fill),
        muted(lang.hertz()),
    ]
    .align_x(Center)
    .spacing(gap::XS)
    .height(Fill)
    .into()
}
