mod playback;

use super::*;
use crate::app::preferences::Action;
use iced::widget::column;
use uikit::layout::Grid;
use uikit::widgets::Toggle;

pub(super) fn view(model: &Model) -> View<'_> {
    let header = row![
        heading("Настройки").width(Fill),
        Button::neutral("Сменить тему")
            .hug()
            .on_press(Msg::NextTheme),
    ]
    .align_y(Center);
    let content = column![
        header,
        row![
            Card::new(playback::startup(model)),
            Card::new(playback::queue(model)),
        ]
        .spacing(gap::MD),
        Card::new(providers(model)).padding([gap::MD, gap::LG]),
        Card::new(playback::network(model)),
        Card::new(menu(model)),
        Card::new(storage(model)),
    ]
    .spacing(gap::MD)
    .padding(scrollbar::safe(0));
    scrollable(content)
        .direction(scrollbar::vertical())
        .style(scrollbar::style())
        .height(Fill)
        .into()
}

fn section(symbol: char, title: &'static str) -> View<'static> {
    row![
        icon(symbol)
            .size(font::ICON_SIZE)
            .line_height(text::LineHeight::Relative(1.0))
            .style(text::primary),
        text(title).size(size::TITLE),
    ]
    .width(Fill)
    .align_y(Center)
    .spacing(gap::SM)
    .into()
}

fn providers(model: &Model) -> View<'_> {
    let active = model.providers.remote().count();
    let total = model.providers.registered_remote().count();
    let header = row![
        section(glyph::LINK, "Провайдеры"),
        Badge::accent(format!("Включено · {active} из {total}")),
    ]
    .align_y(Center);
    let services = model.providers.registered_remote().map(|service| {
        let id = service.id();
        let state = model.providers.find(id).is_some();
        let hint = if service.capabilities().file_links {
            "Аудиофайлы по ссылкам HTTPS"
        } else {
            "Поиск, подборки и плейлисты"
        };
        let symbol = service.icon().unwrap_or(glyph::LINK);
        row![
            icon(symbol).size(font::ICON_SIZE),
            column![text(service.name()).size(size::TITLE), muted(hint)]
                .width(Fill)
                .spacing(gap::XS),
            Toggle::new(state).on_toggle(move |on| Msg::Provider(id, on)),
        ]
        .align_y(Center)
        .spacing(gap::SM)
    });
    let panel = column![
        header,
        Grid::new(total.min(2)).column_gap(gap::XL).extend(services),
        muted("Отключение приостановит загрузки. Скачанные треки останутся доступны."),
        super::account::controls(model),
    ]
    .spacing(gap::SM);
    #[cfg(feature = "youtube")]
    let panel = panel.push(model.providers.find("youtube").map(|_| {
        column![
            Toggle::new(model.config.youtube_player)
                .label("Если нет прямого потока, играть в браузере")
                .on_toggle(|on| Msg::Preference(Action::YouTubePlayer(on))),
            muted("Nightingale управляет официальным плеером YouTube в отдельной вкладке."),
        ]
        .spacing(gap::XS)
    }));
    panel.into()
}

fn menu(model: &Model) -> View<'_> {
    let header = row![
        section(glyph::BARS, "Боковое меню"),
        Button::neutral("Показать всё")
            .hug()
            .on_press_maybe((!model.config.hidden_sidebar.is_empty()).then_some(Msg::ResetSidebar)),
    ]
    .align_y(Center);
    let choices = sidebar::choices().map(|(id, symbol, label)| {
        row![
            icon(symbol)
                .size(gap::XL)
                .line_height(text::LineHeight::Relative(1.0))
                .width(gap::XL)
                .align_x(Center),
            Toggle::new(model.config.sidebar_visible(id))
                .label(label)
                .on_toggle(move |visible| Msg::Sidebar(id, visible)),
        ]
        .align_y(Center)
        .spacing(gap::SM)
    });
    let grid = Grid::new(3).gap(gap::SM).extend(choices);
    column![
        header,
        grid,
        muted("Если скрыть «Настройки», кнопка появится рядом с поиском."),
    ]
    .spacing(gap::MD)
    .into()
}

fn storage(model: &Model) -> View<'_> {
    column![
        row![
            section(glyph::FOLDER, "Хранилище"),
            Button::neutral("Копировать путь")
                .hug()
                .on_press(Msg::Preference(Action::CopyPath)),
        ]
        .align_y(Center),
        text(model.storage.root.display().to_string())
            .font(font::MONO)
            .wrapping(text::Wrapping::WordOrGlyph)
            .size(size::LEAD),
        row![
            Button::secondary("Создать копию базы")
                .width(Fill)
                .on_press(Msg::Library(Library::Backup)),
            Button::secondary("Восстановить базу")
                .width(Fill)
                .on_press(Msg::Dialog(Some(Dialog::Restore))),
            Button::neutral("Очистить кеш")
                .width(Fill)
                .on_press(Msg::Library(Library::ClearCache)),
        ]
        .spacing(gap::SM),
    ]
    .spacing(gap::MD)
    .into()
}
