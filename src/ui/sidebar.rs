use super::*;
use iced::widget::column;

pub(super) fn view(model: &Model) -> View<'_> {
    let catalog = &model.catalog;
    let item = |symbol, label: &'static str, page: Page| {
        let selected = catalog.page == page
            || (page == Page::YouTube && matches!(catalog.page, Page::PublicPlaylist(_)));
        navigation(symbol, label, page, selected)
    };
    let mut list = column![
        row![icon(NOTE).size(32), heading("Nightingale")]
            .align_y(Center)
            .spacing(gap::SM),
        Space::new().height(gap::SM),
        item(glyph::HOME, "Главная", Page::Home),
        item(glyph::FOLDER, "Медиатека", Page::Library),
        item(glyph::STAR, "Избранное", Page::Favorites),
        item(glyph::CLOCK, "История", Page::History),
        item(glyph::LIST_UL, "Очередь", Page::Queue),
        item(glyph::CLOUD_DOWNLOAD, "Загрузки", Page::Downloads),
        item(glyph::DOWNLOAD, "Скачано", Page::Downloaded),
        Space::new().height(gap::SM),
        Badge::accent("Сервисы"),
        item('\u{f16a}', "YouTube Music", Page::YouTube),
        Space::new().height(gap::SM),
        row![
            container(Badge::accent("Плейлисты")).width(Fill),
            tool(
                glyph::PLUS,
                "Новый плейлист",
                Msg::Dialog(Some(Dialog::Playlist))
            ),
        ]
        .align_y(Center),
    ]
    .spacing(gap::XS);
    for (id, name) in &catalog.playlists {
        let page = Page::Playlist(*id, name.clone());
        let current = catalog.page == page;
        list = list.push(navigation(NOTE, name, page, current));
    }
    column![
        scrollable(list.padding(scrollbar::safe(0)))
            .style(scrollbar::style())
            .height(Fill),
        item(glyph::COG, "Настройки", Page::Settings),
    ]
    .spacing(gap::SM)
    .width(198)
    .into()
}

fn navigation<'a>(symbol: char, label: &'a str, page: Page, active: bool) -> View<'a> {
    let label = text(label).size(size::TITLE).wrapping(text::Wrapping::None);
    Button::new(
        row![
            icon(symbol).size(23),
            container(label).clip(true).width(Fill),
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
