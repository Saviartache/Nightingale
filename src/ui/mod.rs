mod catalog;
mod dialog;
mod downloads;
mod frame;
mod icons;
mod player;
mod settings;
mod sidebar;

use super::{Dialog, Field, Library, Message as Msg, Model, Page, Player, Track, Transfer};
pub(super) use frame::{frame, root_style};
use iced::widget::{Column, Row, Space, column, container, row, scrollable, text, tooltip};
use iced::{Center, Element, Fill};
use uikit::badge::Tone;
use uikit::font::{self, glyph, icon};
use uikit::layout::gap;
use uikit::scrollbar;
use uikit::tokens::{ink, radius, type_scale as size};
use uikit::widgets::{Badge, Button, ButtonVariant, Card, TextInput};

type View<'a> = Element<'a, Msg>;

pub(super) fn startup(error: Option<&str>) -> View<'_> {
    let panel = match error {
        Some(reason) => column![
            heading("Не удалось открыть медиатеку"),
            text(reason),
            Button::primary("Повторить").on_press(Msg::Retry),
        ],
        None => column![heading("Nightingale"), muted("Открываем медиатеку…")],
    };
    container(panel.spacing(gap::MD).max_width(500))
        .center(Fill)
        .into()
}

pub(super) fn view<'a>(model: &'a Model, window: &super::chrome::Window) -> View<'a> {
    if model.saving.closing {
        return container(heading("Сохраняем изменения…"))
            .center(Fill)
            .into();
    }
    if window.mini {
        return player::mini(model);
    }
    if let Some(dialog) = &model.dialog {
        return dialog::show(model, dialog, frame::corner(window));
    }
    let content = match &model.catalog.page {
        Page::Settings => settings::view(model),
        Page::Downloads => downloads::view(model),
        _ => catalog::view(model),
    };
    let import = if model.importing == 0 {
        "Импорт"
    } else {
        "Импорт…"
    };
    let search = row![
        TextInput::new("Поиск по медиатеке и YouTube Music", &model.catalog.query)
            .on_input(|s| Msg::Input(Field::Search, s))
            .on_submit(Msg::Find)
            .width(Fill),
        tool(glyph::SEARCH, "Найти", Msg::Find),
        Button::secondary("По ссылке")
            .hug()
            .on_press(Msg::Dialog(Some(Dialog::Link))),
        Button::primary(import)
            .hug()
            .on_press_maybe((model.importing == 0).then_some(Msg::Library(Library::Pick))),
    ]
    .spacing(gap::SM);
    let mut main = column![search, content]
        .width(Fill)
        .height(Fill)
        .spacing(gap::LG);
    if let Some((failed, message)) = &model.notice {
        main = main.push(notice(*failed, message));
    }
    column![
        row![sidebar::view(model), main]
            .spacing(gap::XL)
            .height(Fill),
        player::bar(model),
    ]
    .padding(gap::LG)
    .spacing(gap::LG)
    .into()
}

fn notice(failed: bool, message: &str) -> View<'_> {
    let badge = if failed {
        Badge::new("Ошибка").tone(Tone::Danger)
    } else {
        Badge::new("Готово").tone(Tone::Positive)
    };
    let detail = text(message)
        .size(size::LEAD)
        .wrapping(text::Wrapping::None);
    row![
        badge,
        hint(container(detail).width(Fill).clip(true), message),
        tool(glyph::CLOSE, "Скрыть", Msg::Dismiss),
    ]
    .align_y(Center)
    .spacing(gap::SM)
    .into()
}

fn heading(label: &str) -> iced::widget::Text<'_> {
    text(label)
        .size(size::DISPLAY)
        .wrapping(text::Wrapping::None)
}

fn muted(label: &str) -> iced::widget::Text<'_> {
    text(label)
        .size(size::LEAD)
        .style(|theme: &iced::Theme| text::Style {
            color: Some(ink::level(&theme.palette(), ink::SECONDARY)),
        })
}

fn tool<'a>(symbol: char, label: &'a str, message: Msg) -> View<'a> {
    hint(
        Button::icon(symbol)
            .on_press(message)
            .build()
            .style(uikit::button::tab(false)),
        label,
    )
}

fn hint<'a>(content: impl Into<View<'a>>, label: &'a str) -> View<'a> {
    tooltip(
        content,
        container(text(label).size(size::LEAD))
            .max_width(420)
            .padding(gap::SM)
            .style(uikit::container::card),
        tooltip::Position::FollowCursor,
    )
    .gap(gap::SM)
    .into()
}

fn list_scroll(row: f32) -> impl Fn(scrollable::Viewport) -> Msg {
    move |viewport| {
        let first = (viewport.absolute_offset().y / row) as usize;
        Msg::Scroll(first, (viewport.bounds().height / row).ceil() as usize + 1)
    }
}

fn cover(model: &Model, track: Option<&Track>, side: f32) -> View<'static> {
    if let Some(handle) = track.and_then(|t| model.artwork.get(t)) {
        iced::widget::image(handle)
            .width(side)
            .height(side)
            .content_fit(iced::ContentFit::Cover)
            .border_radius(radius::CONTROL)
            .into()
    } else {
        container(icon(icons::MUSIC_NOTE).size(side * 0.75))
            .style(uikit::container::card)
            .center(side)
            .into()
    }
}

fn selected(active: bool) -> ButtonVariant {
    if active {
        ButtonVariant::Primary
    } else {
        ButtonVariant::Neutral
    }
}

fn artist<'a>(model: &Model, track: &'a Track) -> &'a str {
    if track.artist.is_empty() {
        model
            .providers
            .get(&track.provider)
            .map_or("—", |p| p.name())
    } else {
        &track.artist
    }
}

fn time(ms: u64) -> String {
    let seconds = ms / 1_000;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}
