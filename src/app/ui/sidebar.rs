mod menu;
mod services;

use super::*;
use crate::app::service_order::SHORTCUTS;
use crate::downloads::Status;
use iced::widget::column;

type Entry = (&'static str, char, fn(Language) -> &'static str, Page);

const ROW_HEIGHT: f32 = 34.0;

const COLLECTION: &[Entry] = &[
    ("home", icons::HOME, Language::home, Page::Home),
    (
        "library",
        icons::MUSIC_BOX_MULTIPLE,
        Language::library,
        Page::Library,
    ),
    (
        "favorites",
        icons::STAR,
        Language::favorites,
        Page::Favorites,
    ),
];
const PLAYBACK: &[Entry] = &[
    ("history", icons::HISTORY, Language::history, Page::History),
    ("queue", icons::QUEUE, Language::queue, Page::Queue),
];
const FILES: &[Entry] = &[
    (
        "downloads",
        icons::CLOUD_DOWNLOAD,
        Language::downloads,
        Page::Downloads,
    ),
    (
        "downloaded",
        icons::DOWNLOAD_CIRCLE,
        Language::downloaded,
        Page::Downloaded,
    ),
];

fn pages() -> impl Iterator<Item = &'static Entry> {
    COLLECTION.iter().chain(PLAYBACK).chain(FILES)
}

pub(super) fn choices(lang: Language) -> impl Iterator<Item = (&'static str, &'static str)> {
    pages()
        .map(move |&(id, _, label, _)| (id, label(lang)))
        .chain([
            ("services", lang.services()),
            ("playlists", lang.quick_access()),
            ("settings", lang.settings()),
        ])
}

impl Model {
    pub(in crate::app) fn start_page(&self) -> Page {
        pages()
            .find(|(id, ..)| self.config.sidebar_visible(id))
            .map_or(Page::Settings, |(.., page)| page.clone())
    }
}

pub(super) fn view(model: &Model) -> Option<View<'_>> {
    let lang = model.config.language;
    let catalog = &model.catalog;
    let visible = |id| model.config.sidebar_visible(id);
    let mut services = if visible("services") {
        model.sidebar_services()
    } else {
        Vec::new()
    };
    if services.is_empty()
        && !visible("playlists")
        && !visible("settings")
        && !pages().any(|(id, ..)| visible(id))
    {
        return None;
    }
    let items = |entries: &'static [Entry]| {
        entries
            .iter()
            .filter(|(id, ..)| visible(id))
            .map(|(_, symbol, name, page)| navigation(model, *symbol, page.clone(), name(lang)))
    };
    let mut list = Column::with_children(items(COLLECTION)).spacing(gap::XS);
    if !services.is_empty() {
        if services.len() > SHORTCUTS {
            let expanded = catalog.services_expanded;
            let (symbol, title) = if expanded {
                (glyph::CHEVRON_UP, lang.collapse())
            } else {
                (glyph::CHEVRON_DOWN, lang.all_services())
            };
            list = list.push(item(
                symbol,
                title,
                Msg::ToggleServices,
                false,
                services.len(),
            ));
            if !expanded {
                model.prioritize_shortcuts(&mut services);
                services.truncate(SHORTCUTS);
            }
        } else {
            list = list.push(section(lang.services()));
        }
        list = list.push(services::view(model, services));
    }
    for (title, entries) in [(lang.player(), PLAYBACK), (lang.on_device(), FILES)] {
        let mut group = items(entries).peekable();
        if group.peek().is_some() {
            list = list.push(section(title)).extend(group);
        }
    }
    if visible("playlists") {
        list = list.push(section(lang.quick_access()));
        for &index in &catalog.quick_access {
            let (id, name) = &catalog.playlists[index];
            let page = catalog.playlist_page(*id, name);
            let symbol = if matches!(page, Page::Smart(..)) {
                glyph::BOLT
            } else {
                icons::PLAYLIST_MUSIC
            };
            list = list.push(navigation(model, symbol, page, name));
        }
        list = list.push(item(
            icons::PLAYLIST_PLUS,
            lang.new_playlist(),
            Msg::Dialog(Some(Dialog::Playlist)),
            false,
            0,
        ));
    }
    let footer =
        visible("settings").then(|| navigation(model, icons::COG, Page::Settings, lang.settings()));
    let menu = column![List::Panel.view(list), footer]
        .spacing(gap::SM)
        .width(200);
    Some(menu.into())
}

fn section(title: &'static str) -> View<'static> {
    container(muted(title).size(size::BODY))
        .padding(iced::Padding::new(gap::XS).top(gap::SM).left(gap::MD))
        .into()
}

fn navigation<'a>(model: &Model, symbol: char, page: Page, name: &'a str) -> View<'a> {
    let active = match page {
        Page::Service(id) => model.catalog.page.service_id() == Some(id),
        Page::Home if matches!(model.catalog.page, Page::Search(_)) => {
            model.catalog.page.service_id().is_none()
        }
        _ => model.catalog.page == page,
    };
    let count = match page {
        Page::Queue => model.player.queue.tracks.len(),
        Page::Library => model.catalog.playlists.len(),
        Page::Downloads => model
            .downloads
            .values()
            .filter(|progress| matches!(progress.status, Status::Running | Status::Queued))
            .count(),
        _ => 0,
    };
    item(symbol, name, Msg::Navigate(page), active, count)
}

fn item(symbol: char, name: &str, action: Msg, active: bool, count: usize) -> View<'_> {
    let tone = if active {
        LabelTone::Accent
    } else {
        LabelTone::Normal
    };
    let entry = row![
        icons::mark(symbol, font::ICON_SIZE).width(gap::XL),
        label(name, size::TITLE, tone),
        (count > 0).then(|| Badge::accent(count.to_string())),
    ]
    .align_y(Center)
    .spacing(gap::SM);
    Button::new(entry)
        .height(ROW_HEIGHT)
        .width(Fill)
        .on_press(action)
        .build()
        .style(uikit::button::tab(active))
        .into()
}
