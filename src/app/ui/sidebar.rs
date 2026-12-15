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
    ("queue", icons::PLAYLIST_PLAY, "Очередь", Page::Queue),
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

pub(super) fn choices() -> impl Iterator<Item = (&'static str, char, &'static str)> {
    pages()
        .map(|&(id, symbol, label, _)| (id, symbol, label))
        .chain([
            ("services", icons::MUSIC_NOTE, "Сервисы"),
            ("playlists", icons::PLAYLIST_MUSIC, "Быстрый доступ"),
            ("settings", icons::COG, "Настройки"),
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
    let mut list = Column::new().spacing(gap::XS);
    if let Some(items) = group(model, COLLECTION) {
        list = list.push(items);
    }
    if services {
        list = list.push(section("Сервисы"));
        for service in model.providers.services() {
            let symbol = service.icon();
            list = list.push(navigation(
                model,
                symbol.unwrap_or(icons::MUSIC_NOTE),
                Page::Service(service.id()),
                symbol.is_none().then(|| service.name()),
            ));
        }
    }
    for (title, items) in [("Плеер", PLAYBACK), ("На устройстве", FILES)] {
        if let Some(items) = group(model, items) {
            list = list.push(section(title)).push(items);
        }
    }
    if visible("playlists") {
        list = list.push(section("Быстрый доступ"));
        for &index in &catalog.quick_access {
            let (id, name) = &catalog.playlists[index];
            let page = Page::Playlist(*id, name.clone());
            list = list.push(navigation(model, icons::PLAYLIST_MUSIC, page, Some(name)));
        }
        list = list.push(
            Button::icon(icons::PLAYLIST_PLUS)
                .variant(ButtonVariant::Neutral)
                .on_press(Msg::Dialog(Some(Dialog::Playlist))),
        );
    }
    let footer = visible("settings").then(|| navigation(model, icons::COG, Page::Settings, None));
    let menu = column![
        scrollable(list.padding(scrollbar::safe(0)))
            .direction(scrollbar::vertical())
            .style(scrollbar::style())
            .height(Fill),
        footer,
    ]
    .spacing(gap::SM)
    .width(200);
    Some(menu.into())
}

fn group(model: &Model, entries: &[Entry]) -> Option<View<'static>> {
    let mut items = entries
        .iter()
        .filter(|(id, ..)| model.config.sidebar_visible(id))
        .map(|(_, symbol, _, page)| navigation(model, *symbol, page.clone(), None));
    Some(row![items.next()?].extend(items).spacing(gap::SM).into())
}

fn section(title: &'static str) -> View<'static> {
    container(muted(title).size(size::BODY))
        .padding(iced::Padding::new(gap::XS).top(gap::SM))
        .into()
}

fn navigation<'a>(model: &Model, symbol: char, page: Page, name: Option<&'a str>) -> View<'a> {
    let active = model.catalog.page == page
        || matches!(
            (&page, &model.catalog.page),
            (Page::Service(service), Page::PublicPlaylist(provider, _)) if service == provider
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
    let tone = if active {
        LabelTone::Accent
    } else {
        LabelTone::Normal
    };
    let entry = row![
        icon(symbol)
            .size(font::ICON_SIZE)
            .line_height(1.0)
            .width(uikit::control::CONTROL_HEIGHT)
            .align_x(Center),
        name.map(|name| label(name, size::TITLE, tone)),
        (count > 0).then(|| Badge::accent(count.to_string())),
    ]
    .align_y(Center);
    Button::new(entry)
        .padding(0)
        .width(if name.is_some() { Fill } else { iced::Shrink })
        .on_press(Msg::Navigate(page))
        .build()
        .style(uikit::button::tab(active))
        .into()
}
