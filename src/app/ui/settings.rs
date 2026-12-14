use super::*;
use iced::widget::column;
use uikit::widgets::{Slider, Toggle};

pub(super) fn view(model: &Model) -> View<'_> {
    let content = column![
        heading("Настройки"),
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
