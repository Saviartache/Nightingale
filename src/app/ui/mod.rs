mod catalog;
mod dialog;
mod downloads;
mod equalizer;
mod frame;
mod fullscreen;
mod line_effects;
mod mini;
mod player;
mod provider_badge;
mod select;
mod settings;
mod sidebar;
mod viewport;

#[cfg(all(test, feature = "desktop-test"))]
#[path = "../../../tests/app/buttons.rs"]
mod buttons;
#[cfg(test)]
#[path = "../../../tests/app/ellipsis.rs"]
mod ellipsis;
#[cfg(all(test, feature = "desktop-test"))]
#[path = "../../../tests/app/history.rs"]
mod history;

use super::{Dialog, Field, Library, Message as Msg, Model, Page, Player, Track, Transfer};
use crate::i18n::Language;
pub(super) use frame::{frame, root_style};
use iced::widget::{Column, Row, Space, column, container, row, text};
use iced::{Center, Element, Fill};
use select::{Choice, select};
use uikit::badge::Tone;
use uikit::font::{self, glyph, icon};
use uikit::layout::gap;
use uikit::text::{heading, muted};
use uikit::tokens::{ink, radius, type_scale as size};
use uikit::widgets::ellipsis::Tone as LabelTone;
use uikit::widgets::icons::tool;
use uikit::widgets::{
    Badge, Button, ButtonVariant, Card, Cover, Ellipsis, Notice, TextInput, icons,
};
use unicode_segmentation::UnicodeSegmentation;
use viewport::List;

type View<'a> = Element<'a, Msg>;
pub(super) const TRACK_ROW: f32 = 60.0;
pub(super) const DOWNLOAD_ROW: f32 = 116.0;

pub(super) fn startup(error: Option<&(Language, String)>) -> View<'_> {
    let panel = match error {
        Some((lang, reason)) => column![
            heading(lang.open_failed()),
            text(lang.message(reason)),
            icons::button(glyph::REFRESH)
                .variant(ButtonVariant::Primary)
                .on_press(Msg::Retry),
        ],
        None => column![heading("Nightingale"), icon(glyph::SPINNER)].align_x(Center),
    };
    container(panel.spacing(gap::MD).max_width(500))
        .center(Fill)
        .into()
}

pub(super) fn view<'a>(model: &'a Model, window: &super::chrome::Window) -> View<'a> {
    if model.saving.closing {
        let lang = model.config.language;
        let message = if matches!(model.updates, super::updates::State::Restarting) {
            lang.update_restarting()
        } else {
            lang.saving_changes()
        };
        return container(heading(message)).center(Fill).into();
    }
    if window.mini_layout {
        return mini::view(model, window);
    }
    if model.fullscreen.open() {
        return fullscreen::view(model, frame::corner(window));
    }
    if let Some(dialog) = &model.dialog {
        return dialog::show(model, dialog, frame::corner(window));
    }
    let content = match &model.catalog.page {
        Page::Settings => settings::view(model),
        Page::Downloads => downloads::view(model),
        _ => catalog::view(model),
    };
    let search = row![
        catalog::search_kind(model),
        TextInput::new(model.config.language.search_or_link(), &model.catalog.query)
            .id("global-search")
            .on_input(|s| Msg::Input(Field::Search, s))
            .on_submit(Msg::Find)
            .width(Fill),
        tool(glyph::SEARCH, Msg::Find),
        link_button(model, ButtonVariant::Secondary),
        if model.importing == 0 {
            file_picker()
        } else {
            icons::button(glyph::SPINNER).variant(ButtonVariant::Primary)
        },
        (!model.config.sidebar_visible("settings"))
            .then(|| tool(icons::COG, Msg::Navigate(Page::Settings))),
    ]
    .spacing(gap::SM);
    let browser = column![search, content]
        .width(Fill)
        .height(Fill)
        .spacing(gap::SM);
    let mut main = column![equalizer::overlay(model, browser)].spacing(gap::LG);
    if matches!(model.updates, super::updates::State::Downloading(_))
        && model.catalog.page != Page::Settings
    {
        main = main.push(muted(model.config.language.update_downloading()));
    }
    if let Some(panel) = notice(model) {
        main = main.push(panel);
    }
    let sidebar = sidebar::view(model).map(|view| equalizer::backdrop(model, view));
    column![
        row![sidebar, main].spacing(gap::XL).height(Fill),
        player::bar(model),
    ]
    .padding(gap::LG)
    .spacing(gap::LG)
    .into()
}

fn link_button(model: &Model, variant: ButtonVariant) -> Option<Button<'static, Msg>> {
    model.providers.remote().next()?;
    Some(
        icons::button(glyph::LINK)
            .variant(variant)
            .on_press(Msg::Dialog(Some(Dialog::Link))),
    )
}

fn file_picker() -> Button<'static, Msg> {
    icons::button(glyph::FOLDER_OPEN)
        .variant(ButtonVariant::Primary)
        .on_press(Msg::Library(Library::Pick))
}

fn notice(model: &Model) -> Option<View<'_>> {
    let (failed, message) = model.notice.as_ref()?;
    Some(notice_panel(
        model.config.language,
        *failed,
        message,
        Some(tool(glyph::CLOSE, Msg::Dismiss)),
    ))
}

fn notice_panel<'a>(
    lang: Language,
    failed: bool,
    message: &'a str,
    dismiss: Option<View<'a>>,
) -> View<'a> {
    let message = lang.message(message);
    let notice = if failed {
        Notice::danger(message).title(lang.error())
    } else {
        Notice::success(message).title(lang.done())
    };
    match dismiss {
        Some(button) => notice.dismiss(button).into(),
        None => notice.into(),
    }
}

fn cover(model: &Model, track: Option<&Track>, side: f32) -> View<'static> {
    rounded_cover(model, track, side, radius::CONTROL.into(), 0.0)
}

fn rounded_cover(
    model: &Model,
    track: Option<&Track>,
    side: f32,
    corners: iced::border::Radius,
    controls_height: f32,
) -> View<'static> {
    use uikit::Sizable;

    let handle = track.and_then(|t| model.artwork.thumbnail(t));
    Cover::new(handle, move || {
        icon(icons::MUSIC_NOTE).size((side - controls_height) * 0.75)
    })
    .wh(side, side)
    .radius(corners)
    .into()
}

fn selected(active: bool) -> ButtonVariant {
    if active {
        ButtonVariant::Primary
    } else {
        ButtonVariant::Neutral
    }
}

fn graphemes(value: &str) -> Vec<usize> {
    value.grapheme_indices(true).map(|(i, _)| i).collect()
}

fn label(value: &str, size: f32, tone: LabelTone) -> View<'_> {
    Ellipsis::new(value, size, tone, graphemes).into()
}

fn artist<'a>(model: &Model, track: &'a Track, size: f32) -> View<'a> {
    let name = track.artist.trim();
    if name.is_empty() {
        let source = model
            .providers
            .find(&track.provider)
            .map_or("—", |p| model.config.language.provider(p.name()));
        return label(source, size, LabelTone::Muted);
    }
    artist_link(name, size, LabelTone::Muted)
}

fn artist_link(name: &str, size: f32, tone: LabelTone) -> View<'_> {
    Ellipsis::new(name, size, tone, graphemes).link(move || Msg::FindArtist(name.to_owned()))
}

fn time(ms: u64) -> String {
    let seconds = ms / 1_000;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}
