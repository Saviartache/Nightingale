use super::*;
use crate::app::account::{Action, Operation, Setup};
use iced::widget::column;

pub(super) fn controls(model: &Model) -> Option<View<'_>> {
    let service = model
        .providers
        .services()
        .find(|p| p.capabilities().account)?;
    let id = service.id();
    let connected = model.account.connected == Some(id);
    let manual = !connected && !service.capabilities().login_configured;
    let expanded = manual && model.account.setup.open && model.account.busy.is_none();
    let logging_in = model.account.busy == Some(Operation::Login);
    let (label, action) = if logging_in {
        ("Отменить", Action::Cancel)
    } else if connected {
        ("Выйти", Action::Start(id, Operation::Logout))
    } else if expanded {
        ("Свернуть", Action::ToggleSetup)
    } else if manual {
        ("Настроить вход", Action::ToggleSetup)
    } else {
        ("Войти через Google", Action::Start(id, Operation::Login))
    };
    let hint = match model.account.busy {
        Some(Operation::Restore) => "Проверяем сохранённый вход…",
        Some(Operation::Login) => "Завершите вход в системном браузере",
        Some(Operation::Logout) => "Отключаем аккаунт…",
        None if connected => "Подключён · доступ только для чтения",
        None if expanded => {
            "Включите YouTube Data API v3 и создайте OAuth-клиент типа Desktop app."
        }
        None => "Войдите, чтобы открыть свои плейлисты и понравившиеся треки YouTube.",
    };
    let button = Button::secondary(label).hug().on_press_maybe(
        (logging_in || model.account.busy.is_none()).then_some(Msg::Account(action)),
    );
    let info = column![text("Аккаунт Google").size(size::TITLE), muted(hint)]
        .width(Fill)
        .spacing(gap::XS);
    let mut body = column![row![info, button].align_y(Center).spacing(gap::MD)].spacing(gap::SM);
    if expanded {
        body = body.push(setup(&model.account.setup, id));
    }
    if let Some(error) = &model.account.error {
        body = body.push(container(text(error)).style(Tone::Danger.appearance()));
    }
    Some(body.into())
}

fn setup<'a>(form: &'a Setup, id: &'static str) -> View<'a> {
    let submit = Msg::Account(Action::Start(id, Operation::Login));
    let fields = row![
        TextInput::new("Client ID", &form.client_id)
            .on_input(|s| Msg::Account(Action::ClientId(s)))
            .on_submit(submit.clone()),
        TextInput::new("Client secret (необязательно)", &form.client_secret)
            .secure(true)
            .on_input(|s| Msg::Account(Action::ClientSecret(s)))
            .on_submit(submit.clone()),
    ]
    .spacing(gap::SM);
    let actions = row![
        Button::secondary("Открыть Google Cloud")
            .hug()
            .on_press(Msg::Account(Action::Console(id))),
        Space::new().width(Fill),
        Button::primary("Войти через Google")
            .hug()
            .on_press_maybe((!form.client_id.trim().is_empty()).then_some(submit)),
    ]
    .spacing(gap::SM);
    column![fields, actions].spacing(gap::SM).into()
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
