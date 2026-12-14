use super::*;
use iced::widget::column;
use uikit::control::CONTROL_HEIGHT;

const PAGES: &[(&str, char, &str, Page)] = &[
    ("home", icons::HOME, "Главная", Page::Home),
    (
        "library",
        icons::MUSIC_BOX_MULTIPLE,
        "Медиатека",
        Page::Library,
    ),
    ("favorites", icons::STAR, "Избранное", Page::Favorites),
    ("history", icons::HISTORY, "История", Page::History),
    ("queue", icons::PLAYLIST_PLAY, "Очередь", Page::Queue),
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

pub(super) fn choices() -> impl Iterator<Item = (&'static str, char, &'static str)> {
    PAGES
        .iter()
        .map(|&(id, symbol, label, _)| (id, symbol, label))
        .chain([
            ("services", icons::MUSIC_NOTE, "Сервисы"),
            ("playlists", icons::PLAYLIST_MUSIC, "Плейлисты"),
            ("settings", icons::COG, "Настройки"),
        ])
}

impl Model {
    pub(in crate::app) fn start_page(&self) -> Page {
        PAGES
            .iter()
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
        && !PAGES.iter().any(|(id, ..)| visible(id))
    {
        return None;
    }
    let item = |symbol, label: &'static str, page: Page| {
        let selected = catalog.page == page
            || matches!(
                (&page, &catalog.page),
                (Page::Service(service), Page::PublicPlaylist(provider, _)) if service == provider
            );
        navigation(symbol, label, page, selected)
    };
    let mut list = Column::new().spacing(gap::XS);
    for (id, symbol, label, page) in PAGES {
        if visible(id) {
            list = list.push(item(*symbol, label, page.clone()));
        }
    }
    if services {
        list = list
            .push(Space::new().height(gap::SM))
            .push(Badge::accent("Сервисы"));
        for service in model.providers.services() {
            list = list.push(item(
                service.icon().unwrap_or(icons::MUSIC_NOTE),
                service.name(),
                Page::Service(service.id()),
            ));
        }
    }
    if visible("playlists") {
        list = list.push(Space::new().height(gap::SM)).push(
            row![
                container(Badge::accent("Плейлисты")).width(Fill),
                tool(glyph::PLUS, Msg::Dialog(Some(Dialog::Playlist))),
            ]
            .align_y(Center),
        );
        for (id, name) in &catalog.playlists {
            let page = Page::Playlist(*id, name.clone());
            let current = catalog.page == page;
            list = list.push(navigation(icons::PLAYLIST_MUSIC, name, page, current));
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
    .width(198);
    Some(menu.into())
}

fn navigation<'a>(symbol: char, label: &'a str, page: Page, active: bool) -> View<'a> {
    let tone = if active {
        LabelTone::Accent
    } else {
        LabelTone::Normal
    };
    Button::new(
        row![
            icon(symbol)
                .size(CONTROL_HEIGHT)
                .line_height(text::LineHeight::Relative(1.0))
                .width(gap::XL)
                .align_x(Center),
            ellipsis::label(label, size::TITLE, tone),
        ]
        .align_y(Center)
        .spacing(gap::MD),
    )
    .width(Fill)
    .on_press(Msg::Navigate(page))
    .build()
    .style(uikit::button::tab(active))
    .into()
}
