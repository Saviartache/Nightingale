mod catalog;
mod dialog;
mod downloads;
mod equalizer;
mod frame;
mod fullscreen;
mod line_effects;
mod lyrics;
mod mini;
mod player;
mod provider_badge;
mod settings;
mod sidebar;
mod viewport;

#[cfg(all(test, feature = "desktop-test"))]
#[path = "../../../tests/app/buttons.rs"]
mod buttons;
#[cfg(all(test, feature = "desktop-test"))]
#[path = "../../../tests/app/history.rs"]
mod history;
#[cfg(all(test, feature = "desktop-test"))]
#[path = "../../../tests/app/select.rs"]
mod select_tests;

use super::{Dialog, Field, Library, Message as Msg, Model, Page, Player, Track, Transfer};
use crate::i18n::Language;
pub(super) use frame::frame;
use uikit::font::glyph;
use uikit::layout::gap;
use uikit::tokens::type_scale as size;
use uikit::widgets::badge::Tone;
use uikit::widgets::ellipsis::Tone as LabelTone;
use uikit::widgets::media::{self, Scale, time};
use uikit::widgets::{
    Badge, Button, ButtonVariant, Card, Column, Ellipsis, EmptyState, Icon, Label, MenuItem,
    Notice, ScrollList, Select, Space, TextInput, action_row, column, container, icons, row,
};
use uikit::{Center, Element, Fill};

type View<'a> = Element<'a, Msg>;
pub(super) const TRACK_ROW: f32 = media::tracks::HEIGHT;
pub(super) const DOWNLOAD_ROW: f32 = uikit::widgets::progress::TRANSFER_HEIGHT;

pub(super) fn startup(error: Option<&(Language, String)>) -> View<'_> {
    match error {
        Some((lang, reason)) => EmptyState::new(lang.open_failed())
            .detail(lang.message(reason))
            .actions(
                Button::icon(glyph::REFRESH)
                    .variant(ButtonVariant::Primary)
                    .on_press(Msg::Retry),
            )
            .into(),
        None => EmptyState::new("Nightingale").icon(glyph::SPINNER).into(),
    }
}

pub(super) fn view<'a>(model: &'a Model, window: &super::chrome::Window) -> View<'a> {
    if model.saving.closing {
        let lang = model.config.language;
        let message = if matches!(model.updates, super::updates::State::Restarting) {
            lang.update_restarting()
        } else {
            lang.saving_changes()
        };
        return EmptyState::new(message).into();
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
        _ if model.catalog.lyrics_open => lyrics::view(model, Scale::Regular),
        Page::Settings => settings::view(model),
        Page::Downloads => downloads::view(model),
        _ => catalog::view(model),
    };
    let search = action_row![
        catalog::search_kind(model),
        TextInput::new(model.config.language.search_or_link(), &model.catalog.query)
            .id("global-search")
            .on_input(|s| Msg::Input(Field::Search, s))
            .on_submit(Msg::Find)
            .width(Fill),
        Button::tool(glyph::SEARCH, Msg::Find),
        link_button(model, ButtonVariant::Secondary),
        if model.importing == 0 {
            file_picker()
        } else {
            Button::icon(glyph::SPINNER).variant(ButtonVariant::Primary)
        },
        (!model.config.sidebar_visible("settings"))
            .then(|| Button::tool(icons::COG, Msg::Navigate(Page::Settings))),
    ];
    let browser = column![search, content]
        .width(Fill)
        .height(Fill)
        .spacing(gap::SM);
    let mut main = column![equalizer::overlay(model, browser)].spacing(gap::LG);
    if matches!(model.updates, super::updates::State::Downloading(_))
        && model.catalog.page != Page::Settings
    {
        main = main.push(Label::muted(model.config.language.update_downloading()));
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
        Button::icon(glyph::LINK)
            .variant(variant)
            .on_press(Msg::Dialog(Some(Dialog::Link))),
    )
}

fn file_picker() -> Button<'static, Msg> {
    Button::icon(glyph::FOLDER_OPEN)
        .variant(ButtonVariant::Primary)
        .on_press(Msg::Library(Library::Pick))
}

fn notice(model: &Model) -> Option<View<'_>> {
    let (failed, message) = model.notice.as_ref()?;
    Some(notice_panel(
        model.config.language,
        *failed,
        message,
        Some(Button::tool(glyph::CLOSE, Msg::Dismiss).into()),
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

fn artist<'a>(model: &Model, track: &'a Track, size: f32) -> View<'a> {
    let name = track.artist.trim();
    if name.is_empty() {
        let source = model
            .providers
            .find(&track.provider)
            .map_or("—", |p| model.config.language.provider(p.name()));
        return Ellipsis::new(source, size, LabelTone::Muted).into();
    }
    artist_link(name, size, LabelTone::Muted)
}

fn artist_link(name: &str, size: f32, tone: LabelTone) -> View<'_> {
    Ellipsis::new(name, size, tone).link(move || Msg::FindArtist(name.to_owned()))
}
