use super::*;
use crate::downloads::Status;
use iced::widget::column;

type Entry = (&'static str, char, &'static str, Page);

const COLLECTION: &[Entry] = &[
    ("home", icons::HOME, "Главная", Page::Home),
    (
        "library",
        icons::MUSIC_BOX_MULTIPLE,
        "Медиатека",
        Page::Library,
    ),
    ("favorites", icons::STAR, "Избранное", Page::Favorites),
];
const PLAYBACK: &[Entry] = &[
    ("history", icons::HISTORY, "История", Page::History),
    ("queue", icons::QUEUE, "Очередь", Page::Queue),
];
const FILES: &[Entry] = &[
    (
        "downloads",
        icons::CLOUD_DOWNLOAD,
        "Загрузки",
        Page::Downloads,
    ),
    (
        "downloaded",
        icons::DOWNLOAD_CIRCLE,
        "Скачано",
        Page::Downloaded,
    ),
];

fn pages() -> impl Iterator<Item = &'static Entry> {
    COLLECTION.iter().chain(PLAYBACK).chain(FILES)
}

pub(super) fn choices() -> impl Iterator<Item = (&'static str, &'static str)> {
    pages().map(|&(id, _, label, _)| (id, label)).chain([
        ("services", "Сервисы"),
        ("playlists", "Быстрый доступ"),
        ("settings", "Настройки"),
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
    let catalog = &model.catalog;
    let visible = |id| model.config.sidebar_visible(id);
    let services = visible("services") && model.providers.services().next().is_some();
    if !services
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
            .map(|(_, symbol, name, page)| navigation(model, *symbol, page.clone(), name))
    };
    let mut list = Column::with_children(items(COLLECTION)).spacing(gap::XS);
    if services {
        list = list.push(section("Сервисы"));
        for service in model.providers.services() {
            list = list.push(navigation(
                model,
                service.icon().unwrap_or(icons::MUSIC_NOTE),
                Page::Service(service.id()),
                service.name(),
            ));
        }
    }
    for (title, entries) in [("Плеер", PLAYBACK), ("На устройстве", FILES)] {
        let mut group = items(entries).peekable();
        if group.peek().is_some() {
            list = list.push(section(title)).extend(group);
        }
    }
    if visible("playlists") {
        list = list.push(section("Быстрый доступ"));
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
            "Новый плейлист",
            Msg::Dialog(Some(Dialog::Playlist)),
            false,
            0,
        ));
    }
    let footer =
        visible("settings").then(|| navigation(model, icons::COG, Page::Settings, "Настройки"));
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
    let active = model.catalog.page == page
        || matches!(
            (&page, &model.catalog.page),
            (Page::Service(service), Page::PublicPlaylist(provider, _)) if service == provider
        )
        || matches!(
            (&page, &model.catalog.page),
            (Page::Service(service), Page::Browse(provider, _)) if service == provider
        );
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
        .height(34)
        .width(Fill)
        .on_press(action)
        .build()
        .style(uikit::button::tab(active))
        .into()
}
