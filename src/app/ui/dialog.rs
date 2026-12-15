mod track;

use super::super::quality::Selection;
use super::*;
use crate::app::catalog::Filter;
use iced::keyboard::{Modifiers, key::Named};
use iced::widget::column;
use std::sync::Arc;
use uikit::widgets::{Modal, Selectable};

#[cfg(all(test, feature = "desktop-test"))]
#[path = "../../../tests/app/dialog.rs"]
mod tests;

pub(super) fn show<'a>(model: &'a Model, dialog: &'a Dialog, radius: f32) -> View<'a> {
    let action = Msg::Library;
    let mut modal = match dialog {
        Dialog::Account(id, token) => account(model, id, token),
        Dialog::Playlist => playlist(model, "Новый плейлист", Library::Create),
        Dialog::SmartPlaylist => playlist(model, "Новый смарт-плейлист", Library::CreateSmart),
        Dialog::Artists => form(model, catalog::artists(model))
            .title("Исполнитель")
            .shortcut(Modifiers::ALT, Named::F2, Msg::Filter(Filter::Reset)),
        Dialog::CopyPlaylist => playlist(model, "Сохранить плейлист", Library::CopyPlaylist),
        Dialog::Add(_) | Dialog::AddAlbum => {
            form(model, playlists(model)).title("Добавить в плейлист")
        }
        Dialog::BaseUrl(id, value) => base_url(model, id, value),
        Dialog::Link => link(model),
        Dialog::Quality(options, choice) => quality(model, options, *choice),
        Dialog::Details(track) => track::details(model, track),
        Dialog::DeletePlaylist(id) => {
            let playlist = match &model.catalog.page {
                Page::Playlist(open, name) | Page::Smart(open, name) if open == id => {
                    Some(label(name, size::TITLE, LabelTone::Normal))
                }
                _ => None,
            };
            form(model, playlist)
                .title("Удалить плейлист?")
                .tone(Tone::Danger)
                .on_enter(action(Library::Delete(*id)))
        }
        Dialog::ClearHistory => form(model, Space::new())
            .title("Очистить историю прослушиваний?")
            .tone(Tone::Danger)
            .on_enter(action(Library::ClearHistory)),
        Dialog::Remove(track) => form(model, label(&track.title, size::TITLE, LabelTone::Normal))
            .title("Удалить копию с устройства?")
            .tone(Tone::Danger)
            .on_enter(action(Library::Remove(track.id.clone()))),
        Dialog::Restore => form(
            model,
            label(
                "Текущая база будет заменена, приложение закроется.",
                size::LEAD,
                LabelTone::Normal,
            ),
        )
        .title("Восстановить медиатеку?")
        .tone(Tone::Caution)
        .on_enter(action(Library::Restore)),
    };
    if matches!(model.notice, Some((true, _))) {
        modal = modal.frame_action("Скрыть ошибку", Msg::Dismiss);
    }
    // The character frame sits farther inside the panel vertically than horizontally.
    modal
        .padding([gap::XL, 18.0])
        .rounded(radius)
        .on_close(Msg::Dialog(None))
        .into()
}

fn playlist<'a>(model: &'a Model, title: &str, action: Library) -> Modal<'a, Msg> {
    let submit = Msg::Library(action);
    let field = TextInput::new("", &model.playlist_name)
        .id("playlist-name")
        .on_input(|s| Msg::Input(Field::Playlist, s))
        .on_submit(submit.clone());
    form(model, field).title(title).on_enter(submit)
}

fn playlists(model: &Model) -> View<'_> {
    if model.catalog.playlists.len() == model.catalog.smart.len() {
        return muted("Сначала создайте плейлист в медиатеке").into();
    }
    let entries = model.catalog.playlists.iter().filter_map(|(id, name)| {
        if model.catalog.smart.contains_key(id) {
            return None;
        }
        Some(
            Selectable::new(label(name, size::TITLE, LabelTone::Normal))
                .on_press(Msg::Library(Library::Add(*id)))
                .into(),
        )
    });
    List::Dialog(260.0).view(Column::with_children(entries).spacing(gap::SM))
}

fn form<'a>(model: &'a Model, content: impl Into<View<'a>>) -> Modal<'a, Msg> {
    let mut body = Column::new().push(content).spacing(gap::SM);
    if let Some((true, reason)) = &model.notice {
        body = body.push(notice_panel(true, reason, None));
    }
    Modal::new(body)
}

fn base_url<'a>(model: &'a Model, id: &str, value: &'a str) -> Modal<'a, Msg> {
    let provider = model.providers.registered_service(id);
    let name = provider.map_or("Сервис", |p| p.name());
    let default = provider
        .and_then(|p| p.default_base_url())
        .unwrap_or_default();
    let apply = Msg::Preference(crate::app::preferences::Action::ApplyBaseUrl);
    let address = TextInput::new("", value)
        .id("provider-url")
        .on_input(|s| Msg::Input(Field::BaseUrl, s))
        .on_submit(apply.clone());
    form(model, address)
        .title(format!("Базовый адрес · {name}"))
        .on_enter(apply)
        .frame_action("По умолчанию", Msg::Input(Field::BaseUrl, default.into()))
}

fn account<'a>(model: &'a Model, id: &str, token: &'a str) -> Modal<'a, Msg> {
    use crate::app::account::Action;
    use crate::plugins::providers::BROWSER_REDIRECT_URI;

    let service = model.providers.registered_service(id);
    let name = service.map_or("Сервис", |p| p.name());
    let browser = service
        .and_then(|p| p.account())
        .is_some_and(|a| a.browser_sign_in());
    let submit = Msg::Account(Action::SignIn);
    let field = TextInput::new("", token)
        .id("provider-token")
        .secure(!browser)
        .on_input(|s| Msg::Input(Field::Token, s))
        .on_submit(submit.clone());
    let (body, help) = if browser {
        let instructions = column![
            text(format!("Подтвердите вход в {name} Premium в браузере")).size(size::LEAD),
            muted("Client ID своего приложения (необязательно)"),
            field,
            muted("Для своего приложения укажите Redirect URI"),
            text(BROWSER_REDIRECT_URI).font(font::MONO).size(size::LEAD),
            muted("Со своим ID нужны два подтверждения — для каталога и плеера."),
        ]
        .spacing(gap::SM);
        (form(model, instructions), "Кабинет разработчика")
    } else {
        (form(model, field), "Как получить токен")
    };
    body.title(format!("Вход · {name}"))
        .on_enter(submit)
        .frame_action(help, Msg::Account(Action::OAuth))
}

fn link(model: &Model) -> Modal<'_, Msg> {
    let add = Msg::Library(Library::Link(false));
    let raw = model.link.trim();
    let page = Page::from_link(&model.providers, raw);
    let download = raw.is_empty()
        || page.is_none()
            && model
                .providers
                .track_link(raw)
                .is_ok_and(|track| model.can_download(&track));
    let input = TextInput::new("", &model.link)
        .id("track-link")
        .on_input(|s| Msg::Input(Field::Link, s))
        .on_submit(add.clone());
    let title = match page {
        Some(page) if page.is_album() => "Открыть альбом",
        Some(Page::Browse(..)) => "Открыть исполнителя",
        Some(_) => "Открыть плейлист",
        None => "Добавить в плейлист по ссылке",
    };
    let modal = form(model, input).title(title).on_enter(add);
    if download {
        modal.frame_action("Скачать", Msg::Library(Library::Link(true)))
    } else {
        modal
    }
}

fn quality<'a>(
    model: &'a Model,
    options: &Arc<Selection>,
    choice: Option<usize>,
) -> Modal<'a, Msg> {
    let download = |label: String, index| {
        let caption = text(label)
            .size(size::TITLE)
            .wrapping(text::Wrapping::None)
            .width(Fill);
        Selectable::new(caption)
            .selected(choice == index)
            .on_press(Msg::Dialog(Some(Dialog::Quality(options.clone(), index))))
    };
    let mut list = column![download("Лучшее доступное качество".into(), None)].spacing(gap::SM);
    for (index, option) in options.common.iter().enumerate() {
        list = list.push(download(option.label(), Some(index)));
    }
    form(model, List::Dialog(260.0).view(list))
        .title(format!("Скачать · {}", options.len()))
        .on_enter(Msg::Transfer(Transfer::Confirm(choice)))
}
