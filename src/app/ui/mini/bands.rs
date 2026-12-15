use super::*;
use crate::app::equalizer::{Action as Eq, PREAMP};
use crate::core::equalizer::{FREQUENCIES, LIMIT, Preset};
use iced::widget::{column, stack};
use uikit::widgets::{Select, VerticalSlider};

const LABEL_HEIGHT: f32 = 18.0;
const SLIDER_WIDTH: f32 = 24.0;
const FOCUS_WIDTH: f32 = 18.0;

#[derive(Clone, Copy, PartialEq, Eq)]
struct Speed(u16);

impl std::fmt::Display for Speed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Скорость {}×", f32::from(self.0) / 100.0)
    }
}

pub(super) fn view(model: &Model) -> View<'static> {
    let eq = model.config.equalizer;
    let curve = eq.curve();
    let gain = curve.level(model.native.sample_rate());
    let pre = Button::new(text(if eq.automatic() { "Авто" } else { "Pre" }).size(size::BODY))
        .padding([0.0, gap::XS])
        .height(LABEL_HEIGHT)
        .on_press(Msg::Equalizer(Eq::Auto(!eq.automatic())))
        .build()
        .style(uikit::button::tab(eq.enabled && eq.automatic()));
    let mut strips = Row::with_capacity(FREQUENCIES.len() + 2)
        .push(strip(model, PREAMP, gain, pre.into()))
        .push(scale());
    for (index, hz) in FREQUENCIES.into_iter().enumerate() {
        let name = if hz < 1000 {
            hz.to_string()
        } else {
            format!("{}к", hz / 1000)
        };
        let label = text(name)
            .size(size::BODY)
            .line_height(iced::Pixels(LABEL_HEIGHT))
            .style(iced::widget::text::secondary);
        strips = strips.push(strip(model, index, curve.gains[index], label.into()));
    }
    column![toolbar(model, gain), strips.height(Fill)]
        .width(Fill)
        .height(Fill)
        .padding(gap::SM)
        .spacing(gap::SM)
        .into()
}

fn toolbar(model: &Model, gain: i8) -> View<'static> {
    let eq = model.config.equalizer;
    let power = Button::new(text(if eq.enabled { "Вкл" } else { "Выкл" }).size(size::LEAD))
        .padding([0.0, gap::XS])
        .height(CONTROL)
        .on_press(Msg::Equalizer(Eq::Bypass))
        .build()
        .style(uikit::button::tab(eq.enabled));
    let speeds = [50, 75, 100, 125, 150, 175, 200].map(Speed);
    let speed = Select::new(speeds, Some(Speed(model.player.speed)), |speed| {
        Msg::Player(Player::Speed(speed.0))
    });
    let preset = Select::new(Preset::ALL, Some(eq.preset), |preset| {
        Msg::Equalizer(Eq::Select(preset))
    });
    let level = model.equalizer_focus.map(|index| {
        let value = eq.curve().gains.get(index).copied().unwrap_or(gain);
        text(format!("{value:+}")).size(size::BODY)
    });
    row![
        power,
        container(level.unwrap_or_else(|| text(""))).width(Fill),
        select::bounded(speed.inline().h(CONTROL).w(138.0)),
        select::bounded(preset.inline().h(CONTROL).w(150.0)),
    ]
    .align_y(Center)
    .spacing(gap::XS)
    .into()
}

fn strip(model: &Model, index: usize, gain: i8, label: View<'static>) -> View<'static> {
    let limit = i16::from(LIMIT);
    let slider = VerticalSlider::new(-limit..=limit, i16::from(gain), move |db| {
        Msg::Equalizer(Eq::Gain(index, db as i8))
    })
    .w(SLIDER_WIDTH)
    .reset_to(0)
    .accented(model.config.equalizer.enabled);
    let slider = mouse_area(slider).on_right_press(Msg::Equalizer(Eq::Gain(index, 0)));
    let focus = (model.equalizer_focus == Some(index)).then(|| {
        container(Space::new().width(FOCUS_WIDTH).height(Fill)).style(|theme: &iced::Theme| {
            let color = uikit::tokens::accent::wash(&theme.palette(), surface::L3);
            container::Style::default()
                .background(color)
                .border(iced::border::rounded(radius::SURFACE))
        })
    });
    let rail = stack![
        container(focus).center_x(SLIDER_WIDTH).height(Fill),
        container(slider).padding(iced::padding::vertical(gap::XS)),
    ];
    column![rail, label]
        .spacing(gap::XS)
        .width(Fill)
        .height(Fill)
        .align_x(Center)
        .into()
}

fn scale() -> View<'static> {
    let tick = |label| muted(label).size(size::BODY);
    column![
        tick("+12 дБ"),
        Space::new().height(Fill),
        tick("0 дБ"),
        Space::new().height(Fill),
        tick("-12 дБ"),
    ]
    .align_x(iced::Right)
    .padding(iced::padding::top(gap::XS).bottom(LABEL_HEIGHT + 2.0 * gap::XS))
    .width(42)
    .height(Fill)
    .into()
}
