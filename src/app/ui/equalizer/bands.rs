use super::*;
use crate::app::equalizer::PREAMP;
use crate::core::equalizer::{FREQUENCIES, LIMIT};
use iced::widget::{column, mouse_area, rule, slider, stack, vertical_slider};
use uikit::color::{mix, with_alpha};

pub(super) fn view(eq: Equalizer, focus: usize, compact: bool, rate: Option<u32>) -> View<'static> {
    let curve = eq.curve();
    let fader = |index, name, gain| strip(index, name, gain, focus, eq.enabled, compact);
    let mut strips = Row::with_capacity(FREQUENCIES.len());
    for (index, hz) in FREQUENCIES.into_iter().enumerate() {
        let label = if hz >= 1000 {
            format!("{}к", hz / 1000)
        } else {
            hz.to_string()
        };
        strips = strips.push(fader(index, label, curve.gains[index]));
    }
    let (label, width) = if compact {
        ("Усил.", 43)
    } else {
        ("Предусиление", 112)
    };
    let gain = fader(PREAMP, label.into(), curve.level(rate));
    let bank = stack![
        container(rule::horizontal(1)).center(Fill),
        strips.width(Fill).height(Fill),
    ];
    row![
        scale(compact),
        bank,
        rule::vertical(1),
        container(gain).width(width),
    ]
    .spacing(if compact { gap::XS } else { gap::MD })
    .height(Fill)
    .into()
}

fn strip(
    index: usize,
    label: String,
    gain: i8,
    focus: usize,
    enabled: bool,
    compact: bool,
) -> View<'static> {
    let limit = i16::from(LIMIT);
    let slider = vertical_slider(-limit..=limit, i16::from(gain), move |db| {
        Msg::Equalizer(Action::Gain(index, db as i8))
    })
    .default(0_i16)
    .width(if compact { 24 } else { 32 })
    .style(move |theme, status| style(theme, status, enabled, compact));
    let slider = mouse_area(slider).on_right_press(Msg::Equalizer(Action::Gain(index, 0)));
    let value = if gain == 0 {
        "0".into()
    } else {
        format!("{gain:+}")
    };
    let font_size = if compact { size::BODY } else { size::TITLE };
    let strip = column![
        text(value).size(font_size).font(font::MONO),
        slider,
        text(label).size(font_size).font(font::MONO),
    ]
    .spacing(if compact { gap::XS } else { gap::MD })
    .align_x(Center)
    .width(Fill)
    .height(Fill);
    container(strip)
        .style(move |theme| {
            if focus != index {
                return container::Style::default();
            }
            let accent = theme.palette().primary;
            container::Style::default()
                .background(with_alpha(accent, 0.1))
                .border(iced::border::rounded(radius::CONTROL))
        })
        .into()
}

fn scale(compact: bool) -> View<'static> {
    let spacer = || Space::new().height(Fill);
    let marker = |label| muted(label).size(size::BODY).font(font::MONO);
    let units = if compact { size::BODY } else { size::TITLE };
    column![
        muted("дБ").size(units),
        column![
            marker("+12"),
            spacer(),
            marker("0"),
            spacer(),
            marker("-12")
        ]
        .align_x(Center)
        .height(Fill),
        muted("Гц").size(units),
    ]
    .align_x(Center)
    .spacing(if compact { gap::XS } else { gap::MD })
    .height(Fill)
    .into()
}

fn style(
    theme: &iced::Theme,
    status: slider::Status,
    enabled: bool,
    compact: bool,
) -> slider::Style {
    let palette = theme.palette();
    let accent = if enabled {
        palette.primary
    } else {
        mix(palette.background, palette.text, 0.45)
    };
    let mut style = slider::default(theme, status);
    style.rail.backgrounds = (
        with_alpha(accent, 0.6).into(),
        with_alpha(palette.text, 0.13).into(),
    );
    style.handle.shape = slider::HandleShape::Rectangle {
        width: if compact { 8 } else { 12 },
        border_radius: gap::XS.into(),
    };
    style.handle.background = match status {
        slider::Status::Active => accent,
        _ => mix(accent, palette.text, 0.25),
    }
    .into();
    style
}
