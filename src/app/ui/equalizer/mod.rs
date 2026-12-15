mod bands;
mod presets;

use super::*;
use crate::app::equalizer::Action;
use crate::core::equalizer::{Equalizer, Preset};
use iced::widget::{column, responsive};
use uikit::widgets::Toggle;

pub(super) fn view(model: &Model, focus: usize) -> View<'_> {
    responsive(move |area| {
        let eq = model.config.equalizer;
        let rate = model.native.sample_rate();
        if area.height < 440.0 || area.width < 760.0 {
            return compact(eq, focus, rate);
        }
        let header = row![
            icon(glyph::SLIDERS).size(22).style(text::primary),
            heading("Эквалайзер").width(Fill),
            power(eq, false),
            tool(glyph::CLOSE, Msg::Equalizer(Action::Toggle)),
        ]
        .align_y(Center)
        .spacing(gap::MD);
        let panel = column![
            presets::controls(eq.preset),
            bands::view(eq, focus, false, rate),
            footer(eq),
        ]
        .spacing(gap::XL)
        .height(Fill);
        let content = column![
            header,
            Card::new(panel).height(Fill).padding(gap::XL),
            playback(model),
        ]
        .spacing(gap::LG)
        .width(Fill)
        .height(Fill)
        .max_width(960);
        container(container(content).max_height(650))
            .padding(gap::XL)
            .center(Fill)
            .into()
    })
    .into()
}

fn compact(eq: Equalizer, focus: usize, rate: Option<u32>) -> View<'static> {
    let header = row![
        power(eq, true),
        presets::select(eq.preset),
        Button::neutral("Сброс")
            .hug()
            .on_press(Msg::Equalizer(Action::Select(Preset::Flat))),
        automatic(eq, "Авто"),
        tool(glyph::CLOSE, Msg::Equalizer(Action::Toggle)),
    ]
    .align_y(Center)
    .spacing(gap::SM);
    column![header, bands::view(eq, focus, true, rate)]
        .spacing(gap::XS)
        .padding([gap::XS, gap::MD])
        .height(Fill)
        .into()
}

fn power(eq: Equalizer, compact: bool) -> Toggle<'static, Msg> {
    let label = match (compact, eq.enabled) {
        (true, _) => "EQ",
        (false, true) => "Включён",
        (false, false) => "Выключен",
    };
    Toggle::new(eq.enabled)
        .label(label)
        .on_toggle(|_| Msg::Equalizer(Action::Bypass))
}

fn automatic(eq: Equalizer, label: &'static str) -> Toggle<'static, Msg> {
    Toggle::new(eq.automatic())
        .label(label)
        .on_toggle(|auto| Msg::Equalizer(Action::Auto(auto)))
}

fn footer(eq: Equalizer) -> View<'static> {
    let hint = if !eq.enabled {
        "Выберите пресет или сдвиньте ползунок, чтобы включить обработку."
    } else if eq.automatic() {
        "ПКМ по полосе — сброс на 0 дБ   ·   Enter — сравнить с оригиналом"
    } else {
        "Если слышны искажения, уменьшите предусиление или включите автоуровень."
    };
    row![muted(hint).width(Fill), automatic(eq, "Автоуровень")]
        .spacing(gap::MD)
        .align_y(Center)
        .into()
}

fn playback(model: &Model) -> View<'_> {
    if let Some((true, reason)) = &model.notice {
        return notice(true, reason);
    }
    let current = model.player.queue.current();
    let title = current.map_or("Нет трека", |track| track.title.as_str());
    row![
        cover(model, current, 36.0),
        label(title, size::TITLE, LabelTone::Normal),
        player::controls(model, false),
        container(player::volume(model)).align_right(Fill),
    ]
    .spacing(gap::MD)
    .align_y(Center)
    .into()
}
