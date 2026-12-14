use super::*;
use iced::widget::column;
use uikit::layout::Grid;
use uikit::widgets::{Slider, Toggle};

pub(super) fn view(model: &Model) -> View<'_> {
    let content = column![
        heading("Настройки"),
        Card::new(providers(model)).padding(gap::LG),
        Card::new(menu(model)).padding(gap::LG),
        Card::new(network(model)).width(Fill).padding(gap::LG),
        Card::new(storage(model)).width(Fill).padding(gap::LG),
    ]
    .spacing(gap::MD)
    .padding(scrollbar::safe(0));
    scrollable(content)
        .style(scrollbar::style())
        .height(Fill)
        .into()
}

fn providers(model: &Model) -> View<'_> {
    let active = model.providers.remote().count();
    let total = model.providers.registered_remote().count();
    let header = row![
        text("Провайдеры").width(Fill),
        Badge::accent(format!("Включено · {active} из {total}")),
    ]
    .align_y(Center);
    let mut list = column![header].spacing(gap::MD);
    for service in model.providers.registered_remote() {
        let id = service.id();
        let state = model.providers.find(id).is_some();
        let hint = if service.capabilities().file_links {
            "Аудиофайлы по ссылкам HTTPS"
        } else {
            "Поиск, подборки и публичные плейлисты"
        };
        let symbol = service.icon().unwrap_or(glyph::LINK);
        list = list.push(
            row![
                icon(symbol).size(font::ICON_SIZE),
                column![text(service.name()).size(size::TITLE), muted(hint)]
                    .width(Fill)
                    .spacing(gap::XS),
                Toggle::new(state).on_toggle(move |on| Msg::Provider(id, on)),
            ]
            .align_y(Center)
            .spacing(gap::MD),
        );
    }
    list.push(muted(
        "При отключении загрузки приостановятся. Скачанные треки останутся доступны.",
    ))
    .into()
}

fn menu(model: &Model) -> View<'_> {
    let header = row![
        text("Боковое меню").width(Fill),
        Button::neutral("Показать всё")
            .hug()
            .on_press_maybe((!model.config.hidden_sidebar.is_empty()).then_some(Msg::ResetSidebar)),
    ]
    .align_y(Center);
    let choices = sidebar::choices().map(|(id, symbol, label)| {
        row![
            icon(symbol)
                .size(font::ICON_SIZE)
                .width(gap::XL)
                .align_x(Center),
            Toggle::new(model.config.sidebar_visible(id))
                .label(label)
                .on_toggle(move |visible| Msg::Sidebar(id, visible)),
        ]
        .align_y(Center)
        .spacing(gap::SM)
    });
    let grid = Grid::new(2)
        .row_gap(gap::MD)
        .column_gap(gap::XL)
        .extend(choices);
    column![
        header,
        grid,
        muted("Если скрыть «Настройки», кнопка появится рядом с поиском."),
    ]
    .spacing(gap::MD)
    .into()
}

fn network(model: &Model) -> View<'_> {
    let config = &model.config;
    let limit = config.download_limit as u8;
    let mut panel = column![text("Сеть и загрузки")];
    if !model.filters.is_empty() {
        panel = panel.push(
            row![
                Toggle::new(config.block_ads).on_toggle(Msg::Block),
                text("Блокировать рекламу и трекеры")
                    .size(size::TITLE)
                    .width(Fill),
                Button::secondary("Обновить")
                    .hug()
                    .on_press(Msg::RefreshRules),
            ]
            .spacing(gap::MD)
            .align_y(Center),
        );
    }
    panel
        .push(
            row![
                text(format!("Одновременных загрузок · {limit}")).size(size::TITLE),
                Slider::new(1..=8u8, limit, |n| Msg::Limit(n.into())),
            ]
            .spacing(gap::LG)
            .align_y(Center),
        )
        .spacing(gap::MD)
        .into()
}

fn storage(model: &Model) -> View<'_> {
    column![
        text("Хранилище"),
        text(model.storage.root.display().to_string())
            .font(font::MONO)
            .size(size::LEAD),
        row![
            Button::secondary("Сделать копию")
                .hug()
                .on_press(Msg::Library(Library::Backup)),
            Button::secondary("Восстановить")
                .hug()
                .on_press(Msg::Dialog(Some(Dialog::Restore))),
            Button::neutral("Очистить кеш")
                .hug()
                .on_press(Msg::Library(Library::ClearCache)),
        ]
        .spacing(gap::SM),
    ]
    .spacing(gap::MD)
    .into()
}
