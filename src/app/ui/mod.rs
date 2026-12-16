mod catalog;
mod dialog;
mod downloads;
mod ellipsis;
mod equalizer;
mod frame;
mod fullscreen;
mod icons;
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
#[cfg(all(test, feature = "desktop-test"))]
#[path = "../../../tests/app/history.rs"]
mod history;

use super::{Dialog, Field, Library, Message as Msg, Model, Page, Player, Track, Transfer};
use crate::i18n::Language;
use ellipsis::{Tone as LabelTone, label};
pub(super) use frame::{frame, root_style};
use iced::widget::{Column, Row, Space, column, container, row, scrollable, text};
use iced::{Center, Element, Fill};
use select::{Choice, select};
use uikit::badge::Tone;
use uikit::font::{self, glyph, icon};
use uikit::layout::gap;
use uikit::scrollbar;
use uikit::tokens::{ink, radius, type_scale as size};
use uikit::widgets::{Badge, Button, ButtonVariant, Card, TextInput};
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
    let (symbol, title) = if failed {
        (glyph::WARNING, lang.error())
    } else {
        (glyph::CHECK_CIRCLE, lang.done())
    };
    let accent = move |theme: &iced::Theme| {
        let colors = theme.extended_palette();
        if failed {
            colors.danger.strong.color
        } else {
            colors.success.strong.color
        }
    };
    let detail = text(lang.message(message))
        .size(size::LEAD)
        .wrapping(text::Wrapping::WordOrGlyph);
    let detail = scrollable(detail.width(Fill))
        .direction(scrollbar::vertical())
        .style(scrollbar::style());
    let marker = row![
        icons::mark(symbol, icons::COMPACT),
        text(title).size(size::TITLE)
    ]
    .align_y(Center)
    .spacing(gap::SM);
    let marker = container(marker).style(move |theme| container::Style {
        text_color: Some(accent(theme)),
        ..Default::default()
    });
    container(
        row![
            marker,
            container(detail).max_height(90).width(Fill),
            dismiss,
        ]
        .align_y(Center)
        .spacing(gap::MD),
    )
    .padding([gap::SM, gap::MD])
    .style(move |theme| {
        let color = accent(theme);
        container::Style {
            background: Some(uikit::color::mix(theme.palette().background, color, 0.095).into()),
            border: iced::Border {
                color: uikit::color::with_alpha(color, 0.45),
                width: 1.0,
                radius: radius::SURFACE.into(),
            },
            ..Default::default()
        }
    })
    .into()
}

fn heading(label: &str) -> iced::widget::Text<'_> {
    text(label)
        .size(size::DISPLAY)
        .wrapping(text::Wrapping::None)
}

fn muted<'a>(label: impl text::IntoFragment<'a>) -> iced::widget::Text<'a> {
    text(label)
        .size(size::LEAD)
        .style(|theme: &iced::Theme| text::Style {
            color: Some(ink::level(&theme.palette(), ink::SECONDARY)),
        })
}

fn tool<'a>(symbol: char, message: impl Into<Option<Msg>>) -> View<'a> {
    icons::button(symbol)
        .on_press_maybe(message.into())
        .build()
        .style(uikit::button::tab(false))
        .into()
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
    if let Some(handle) = track.and_then(|t| model.artwork.thumbnail(t)) {
        iced::widget::image(handle)
            .width(side)
            .height(side)
            .content_fit(iced::ContentFit::Cover)
            // iced_wgpu 0.14 maps image corners opposite to those of quads.
            .border_radius(iced::border::Radius {
                top_left: corners.bottom_right,
                top_right: corners.bottom_left,
                bottom_left: corners.top_right,
                bottom_right: corners.top_left,
            })
            .into()
    } else {
        let note = icon(icons::MUSIC_NOTE).size((side - controls_height) * 0.75);
        container(note)
            .style(move |theme| {
                let mut style = uikit::container::card(theme);
                style.border.radius = corners;
                style
            })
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
    ellipsis::link(name, size, tone, move || Msg::FindArtist(name.to_owned()))
}

fn time(ms: u64) -> String {
    let seconds = ms / 1_000;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}
