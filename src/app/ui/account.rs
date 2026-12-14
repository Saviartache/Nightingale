use super::*;
use crate::app::account::{Action, Operation};
use iced::widget::column;

pub(super) fn controls(model: &Model) -> Option<View<'_>> {
    let service = model
        .providers
        .services()
        .find(|p| p.capabilities().account)?;
    let id = service.id();
    let connected = model.account.connected == Some(id);
    let (label, op) = if connected {
        ("Выйти", Operation::Logout)
    } else {
        ("Войти через Google", Operation::Login)
    };
    let hint = match model.account.busy {
        Some(Operation::Restore) => "Проверяем сохранённый вход…",
        Some(Operation::Login) => "Завершите вход в системном браузере",
        Some(Operation::Logout) => "Отключаем аккаунт…",
        None if connected => "Подключён · доступ только для чтения",
        None => "Для входа выберите JSON клиента Google OAuth типа Desktop app.",
    };
    let button = Button::secondary(label).hug().on_press_maybe(
        model
            .account
            .busy
            .is_none()
            .then_some(Msg::Account(Action::Start(id, op))),
    );
    let info = column![text("Аккаунт Google").size(size::TITLE), muted(hint)]
        .width(Fill)
        .spacing(gap::XS);
    let mut body = column![row![info, button].align_y(Center).spacing(gap::MD)].spacing(gap::SM);
    if let Some(error) = &model.account.error {
        body = body.push(container(text(error)).style(Tone::Danger.appearance()));
    }
    Some(body.into())
}

pub(super) fn tabs<'a>(model: &'a Model, id: &'static str) -> View<'a> {
    let tab = |label: &'static str, page| {
        Button::neutral(label)
            .variant(selected(model.catalog.page == page))
            .hug()
            .on_press(Msg::Navigate(page))
    };
    let mut tabs = row![tab("Подборки", Page::Service(id))].spacing(gap::SM);
    if model.account.connected == Some(id) {
        tabs = tabs
            .push(tab("Мои плейлисты", Page::AccountLists(id)))
            .push(tab("Понравившиеся", Page::AccountLikes(id)));
        return tabs.align_y(Center).into();
    }
    controls(model).unwrap_or_else(|| tabs.into())
}
