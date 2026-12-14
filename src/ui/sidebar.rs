use super::*;
use iced::widget::column;
use uikit::control::CONTROL_HEIGHT;

pub(super) fn view(model: &Model) -> View<'_> {
    let catalog = &model.catalog;
    let item = |symbol, label: &'static str, page: Page| {
        let selected = catalog.page == page
            || (page == Page::YouTube && matches!(catalog.page, Page::PublicPlaylist(_)));
        navigation(symbol, label, page, selected)
    };
    let mut list = column![
        item(icons::HOME, "Главная", Page::Home),
        item(icons::MUSIC_BOX_MULTIPLE, "Медиатека", Page::Library),
        item(icons::STAR, "Избранное", Page::Favorites),
        item(icons::HISTORY, "История", Page::History),
        item(icons::PLAYLIST_PLAY, "Очередь", Page::Queue),
        item(icons::CLOUD_DOWNLOAD, "Загрузки", Page::Downloads),
        item(icons::DOWNLOAD_CIRCLE, "Скачано", Page::Downloaded),
        Space::new().height(gap::SM),
        Badge::accent("Сервисы"),
        item(icons::YOUTUBE, "YouTube Music", Page::YouTube),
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
        list = list.push(navigation(icons::PLAYLIST_MUSIC, name, page, current));
    }
    column![
        scrollable(list.padding(scrollbar::safe(0)))
            .direction(scrollbar::vertical())
            .style(scrollbar::style())
            .height(Fill),
        container(item(icons::COG, "Настройки", Page::Settings)).padding(scrollbar::safe(0)),
    ]
    .spacing(gap::SM)
    .width(198)
    .into()
}

fn navigation<'a>(symbol: char, label: &'a str, page: Page, active: bool) -> View<'a> {
    let label = text(label)
        .size(size::TITLE)
        .wrapping(text::Wrapping::None)
        .style(move |theme: &iced::Theme| {
            let palette = theme.palette();
            let color = if active {
                uikit::color::mix(palette.text, palette.primary, ink::SECONDARY)
            } else {
                palette.text
            };
            text::Style { color: Some(color) }
        });
    Button::new(
        row![
            icon(symbol)
                .size(CONTROL_HEIGHT)
                .line_height(text::LineHeight::Relative(1.0))
                .width(gap::XL)
                .align_x(Center),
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
