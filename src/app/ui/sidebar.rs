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
    let item = |symbol, label: &'static str, page: Page| {
        let selected = catalog.page == page
            || matches!(
                (&page, &catalog.page),
                (
                    Page::Service(service),
                    Page::PublicPlaylist(provider, _)
                        | Page::AccountLikes(provider)
                        | Page::AccountLists(provider)
                ) if service == provider
            );
        let count = match page {
            Page::Queue => model.player.queue.tracks.len(),
            Page::Library => catalog.playlists.len(),
            Page::Downloads => model
                .downloads
                .values()
                .filter(|progress| matches!(progress.status, Status::Running | Status::Queued))
                .count(),
            _ => 0,
        };
        navigation(symbol, label, page, selected, count)
    };
    let mut list = Column::new().spacing(gap::XS);
    for (id, symbol, label, page) in COLLECTION {
        if visible(id) {
            list = list.push(item(*symbol, label, page.clone()));
        }
    }
    if services {
        list = list.push(section("Сервисы"));
        for service in model.providers.services() {
            list = list.push(item(
                service.icon().unwrap_or(icons::MUSIC_NOTE),
                service.name(),
                Page::Service(service.id()),
            ));
        }
    }
    for (title, items) in [("Плеер", PLAYBACK), ("На устройстве", FILES)] {
        if items.iter().any(|(id, ..)| visible(id)) {
            list = list.push(section(title));
        }
        for (id, symbol, label, page) in items {
            if visible(id) {
                list = list.push(item(*symbol, label, page.clone()));
            }
        }
    }
    if visible("playlists") {
        list = list.push(section("Быстрый доступ")).push(
            Button::neutral("+ Новый плейлист")
                .width(Fill)
                .on_press(Msg::Dialog(Some(Dialog::Playlist))),
        );
        for (id, name) in catalog.playlists.iter().rev().take(5) {
            let page = Page::Playlist(*id, name.clone());
            let current = catalog.page == page;
            list = list.push(navigation(icons::PLAYLIST_MUSIC, name, page, current, 0));
        }
    }
    let footer = visible("settings").then(|| {
        container(item(icons::COG, "Настройки", Page::Settings)).padding(scrollbar::safe(0))
    });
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

fn section(title: &'static str) -> View<'static> {
    container(muted(title).size(size::BODY))
        .padding(iced::Padding::new(gap::XS).top(gap::SM).left(gap::MD))
        .into()
}

fn navigation(symbol: char, label: &str, page: Page, active: bool, count: usize) -> View<'_> {
    let tone = if active {
        LabelTone::Accent
    } else {
        LabelTone::Normal
    };
    Button::new(
        row![
            icon(symbol)
                .size(font::ICON_SIZE)
                .line_height(text::LineHeight::Relative(1.0))
                .width(gap::XL)
                .align_x(Center),
            ellipsis::label(label, size::TITLE, tone),
            (count > 0).then(|| Badge::accent(count.to_string())),
        ]
        .align_y(Center)
        .spacing(gap::SM),
    )
    .height(34)
    .width(Fill)
    .on_press(Msg::Navigate(page))
    .build()
    .style(uikit::button::tab(active))
    .into()
}
