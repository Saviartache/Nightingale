mod pixel_grid;
mod playback;

use super::*;
use crate::app::preferences::Action;
use iced::widget::{column, grid};
use uikit::layout::{Grid, sized};
use uikit::widgets::Toggle;

pub(super) fn view(model: &Model) -> View<'_> {
    let header = row![
        heading("Настройки").width(Fill),
        icons::button(icons::THEME_LIGHT_DARK)
            .variant(ButtonVariant::Neutral)
            .on_press(Msg::NextTheme),
    ]
    .align_y(Center);
    let content = column![
        row![
            Card::new(playback::startup(model)),
            Card::new(playback::queue(model)),
        ]
        .spacing(gap::MD),
        Card::new(continuation(model)),
        Card::new(pixel_grid::view(model.config.pixel_grid)),
        Card::new(providers(model)),
        Card::new(playback::network(model)),
        Card::new(menu(model)),
        Card::new(storage(model)),
    ]
    .spacing(gap::MD);
    List::Panel.view(column![header, content].spacing(gap::SM))
}

pub(super) fn smart_toggle(model: &Model) -> Toggle<'_, Msg> {
    let mut toggle = Toggle::new(model.config.smart_queue).label("Умная очередь");
    if model.config.auto_advance {
        toggle = toggle.on_toggle(|on| Msg::Preference(Action::SmartQueue(on)));
    }
    toggle
}

fn continuation(model: &Model) -> View<'_> {
    let search = Toggle::new(model.config.search_artists)
        .label("Искать по исполнителям у провайдеров")
        .on_toggle(|on| Msg::Preference(Action::SearchArtists(on)));
    let hint = if model.config.auto_advance {
        "В конце очереди подбираем музыку из избранного и плейлистов. Повтор имеет приоритет."
    } else {
        "Чтобы включить умную очередь, разрешите автопереход к следующему треку."
    };
    column![
        row![container(smart_toggle(model)).width(Fill), search].align_y(Center),
        muted(hint),
    ]
    .spacing(gap::SM)
    .into()
}

fn section(title: &str) -> iced::widget::Text<'_> {
    text(title).size(size::TITLE).width(Fill)
}

fn providers(model: &Model) -> View<'_> {
    const MAX_TILE_WIDTH: f32 = 410.0;

    let active = model.providers.remote().count();
    let total = model.providers.registered_remote().count();
    let header = row![
        section("Провайдеры"),
        Badge::accent(format!("Включено · {active} из {total}")),
    ]
    .align_y(Center);
    let services = model.providers.registered_remote().map(|service| {
        let id = service.id();
        let state = model.providers.find(id).is_some();
        let pending = model.login.pending(id);
        let mut switch = Toggle::new(state);
        if !pending {
            switch = switch.on_toggle(move |on| Msg::Provider(id, on));
        }
        let account = service.account();
        let restoring = model.login.restoring(id);
        let waiting = pending && (restoring || account.is_some_and(|a| a.browser_sign_in()));
        let hint = if restoring {
            "Восстанавливаем вход"
        } else if waiting {
            "Ожидаем подтверждения входа в браузере"
        } else {
            service.description()
        };
        let title = row![
            section(service.name()),
            account.map(|account| {
                if waiting {
                    return Button::secondary("Отменить")
                        .hug()
                        .on_press(Msg::Account(model.login.cancel_action(id)));
                }
                if pending {
                    return Button::secondary("Проверяем…").hug();
                }
                let (label, action) = if account.signed_in() {
                    (
                        "Выйти",
                        Msg::Account(crate::app::account::Action::SignOut(id)),
                    )
                } else {
                    (
                        "Войти",
                        Msg::Dialog(Some(Dialog::Account(id, String::new()))),
                    )
                };
                Button::secondary(label).hug().on_press(action)
            }),
            service.base_url().map(|url| {
                let address = url.origin().ascii_serialization();
                Button::secondary("Адрес")
                    .hug()
                    .on_press(Msg::Dialog(Some(Dialog::BaseUrl(id, address))))
            }),
            switch,
        ];
        provider_tile(title, hint)
    });
    let tiles = grid(services).spacing(gap::MD).height(iced::Shrink);
    let tiles = if total <= 2 {
        tiles.columns(total)
    } else {
        tiles.fluid(MAX_TILE_WIDTH)
    };
    column![header, tiles].spacing(gap::MD).into()
}

fn provider_tile<'a>(title: Row<'a, Msg>, hint: &'a str) -> View<'a> {
    let title = title.height(gap::XL).align_y(Center).spacing(gap::SM);
    let description = muted(hint)
        .width(Fill)
        .line_height(size::LEADING)
        .wrapping(text::Wrapping::WordOrGlyph);
    let details = sized(description).min_h(2.0 * size::LEAD * size::LEADING);
    container(column![title, details].spacing(gap::XS))
        .padding([gap::SM, gap::MD])
        .style(uikit::container::list_row)
        .into()
}

fn menu(model: &Model) -> View<'_> {
    let header = row![
        section("Боковое меню"),
        icons::button(glyph::EYE)
            .variant(ButtonVariant::Neutral)
            .on_press_maybe((!model.config.hidden_sidebar.is_empty()).then_some(Msg::ResetSidebar)),
    ]
    .align_y(Center);
    let choices = sidebar::choices().map(|(id, label)| {
        Toggle::new(model.config.sidebar_visible(id))
            .label(label)
            .on_toggle(move |visible| Msg::Sidebar(id, visible))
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
            section("Хранилище"),
            icons::button(glyph::COPY)
                .variant(ButtonVariant::Neutral)
                .on_press(Msg::Preference(Action::CopyPath)),
        ]
        .align_y(Center),
        text(model.storage.root.display().to_string())
            .font(font::MONO)
            .wrapping(text::Wrapping::WordOrGlyph)
            .size(size::LEAD),
        row![
            muted("Резервная копия").width(Fill),
            icons::button(icons::DATABASE_EXPORT).on_press(Msg::Library(Library::Backup)),
            icons::button(icons::DATABASE_IMPORT).on_press(Msg::Dialog(Some(Dialog::Restore))),
            icons::button(icons::BROOM)
                .variant(ButtonVariant::Neutral)
                .on_press(Msg::Library(Library::ClearCache)),
        ]
        .align_y(Center)
        .spacing(gap::SM),
    ]
    .spacing(gap::MD)
    .into()
}
