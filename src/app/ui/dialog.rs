use super::super::quality::Selection;
use super::*;
use iced::widget::column;
use std::sync::Arc;
use uikit::widgets::Modal;

#[cfg(all(test, feature = "desktop-test"))]
#[path = "../../../tests/app/dialog.rs"]
mod tests;

pub(super) fn show<'a>(model: &'a Model, dialog: &'a Dialog, radius: f32) -> View<'a> {
    let action = Msg::Library;
    let modal = match dialog {
        Dialog::Account(id, token) => account(model, id, token),
        Dialog::Playlist => playlist(model, "Новый плейлист", Library::Create),
        Dialog::SmartPlaylist => playlist(model, "Новый смарт-плейлист", Library::CreateSmart),
        Dialog::Artists => super::catalog::artists(model),
        Dialog::CopyPlaylist => playlist(model, "Сохранить плейлист", Library::CopyPlaylist),
        Dialog::Add(_) | Dialog::AddAlbum => {
            form(model, playlists(model)).title("Добавить в плейлист")
        }
        Dialog::BaseUrl(id, value) => base_url(model, id, value),
        Dialog::Link => link(model),
        Dialog::Quality(options, choice) => quality(model, options, *choice),
        Dialog::Details(track) => details(model, track),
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
    // The character frame sits farther inside the panel vertically than horizontally.
    modal
        .padding([gap::XL, 18.0])
        .rounded(radius)
        .on_close(Msg::Dialog(None))
        .into()
}

fn playlist<'a>(model: &'a Model, title: &str, action: Library) -> Modal<'a, Msg> {
    let submit = Msg::Library(action);
    let field = TextInput::new("Название", &model.playlist_name)
        .id("playlist-name")
        .on_input(|s| Msg::Input(Field::Playlist, s))
        .on_submit(submit.clone());
    let origin = if matches!(model.dialog, Some(Dialog::SmartPlaylist)) {
        let source = match &model.catalog.page {
            Page::Playlist(_, name) => name.as_str(),
            _ => "Избранное",
        };
        Some(
            text(format!(
                "Текущие фильтры и сортировка будут автоматически применяться к «{source}»."
            ))
            .size(size::LEAD)
            .wrapping(text::Wrapping::WordOrGlyph),
        )
    } else {
        None
    };
    form(model, column![field, origin].spacing(gap::SM))
        .title(title)
        .on_enter(submit)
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
            Button::new(label(name, size::TITLE, LabelTone::Normal))
                .variant(ButtonVariant::Neutral)
                .width(Fill)
                .on_press(Msg::Library(Library::Add(*id)))
                .into(),
        )
    });
    List::Dialog(260.0).view(Column::with_children(entries).spacing(gap::SM))
}

fn form<'a>(model: &'a Model, content: impl Into<View<'a>>) -> Modal<'a, Msg> {
    let mut body = Column::new().push(content).spacing(gap::SM);
    if let Some((true, reason)) = &model.notice {
        body = body.push(notice(true, reason));
    }
    Modal::new(body)
}

fn base_url<'a>(model: &'a Model, id: &str, value: &'a str) -> Modal<'a, Msg> {
    let provider = model.providers.registered_remote().find(|p| p.id() == id);
    let name = provider.map_or("Сервис", |p| p.name());
    let default = provider
        .and_then(|p| p.default_base_url())
        .unwrap_or_default();
    let apply = Msg::Preference(crate::app::preferences::Action::ApplyBaseUrl);
    let address = TextInput::new("https://", value)
        .id("provider-url")
        .width(Fill)
        .on_input(|s| Msg::Input(Field::BaseUrl, s))
        .on_submit(apply.clone());
    let reset = Button::secondary("По умолчанию")
        .hug()
        .on_press(Msg::Input(Field::BaseUrl, default.into()));
    let save = icons::button(glyph::SAVE).on_press(apply.clone());
    let content = column![
        muted("Укажите доверенный HTTPS-адрес сервиса без пути и параметров."),
        row![address, reset, save].spacing(gap::SM),
    ]
    .spacing(gap::SM);
    form(model, content)
        .title(format!("Базовый адрес · {name}"))
        .on_enter(apply)
}

fn account<'a>(model: &'a Model, id: &str, token: &'a str) -> Modal<'a, Msg> {
    use crate::app::account::Action;
    let name = model
        .providers
        .configured(id)
        .map_or("Сервис", |p| p.name());
    let submit = Msg::Account(Action::SignIn);
    let field = TextInput::new("OAuth-токен", token)
        .id("provider-token")
        .secure(true)
        .width(Fill)
        .on_input(|s| Msg::Input(Field::Token, s))
        .on_submit(submit.clone());
    let actions = row![
        Button::secondary("Как получить токен")
            .hug()
            .on_press(Msg::Account(Action::OAuth)),
        Space::new().width(Fill),
        Button::primary("Войти").hug().on_press(submit.clone()),
    ];
    let content = column![
        muted("Укажите OAuth-токен с доступом к музыке."),
        muted("Он хранится в памяти до выхода или закрытия приложения."),
        field,
        actions,
    ]
    .spacing(gap::MD);
    form(model, content)
        .title(format!("Вход · {name}"))
        .on_enter(submit)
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
    let input = row![
        TextInput::new("https://", &model.link)
            .id("track-link")
            .on_input(|s| Msg::Input(Field::Link, s))
            .on_submit(add.clone())
            .width(Fill),
        download
            .then(|| icons::button(glyph::DOWNLOAD).on_press(Msg::Library(Library::Link(true)))),
    ]
    .spacing(gap::SM);
    let title = match page {
        Some(page) if page.is_album() => "Открыть альбом",
        Some(Page::Browse(..)) => "Открыть исполнителя",
        Some(_) => "Открыть плейлист",
        None => "Добавить в плейлист по ссылке",
    };
    form(model, input).title(title).on_enter(add)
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
        Button::new(caption)
            .variant(selected(choice == index))
            .width(Fill)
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

fn details<'a>(model: &'a Model, track: &'a Track) -> Modal<'a, Msg> {
    let badge = model.providers.badge(track);
    let info = format!(
        "{}   {}   {}",
        track.format,
        track.quality,
        time(track.duration_ms)
    );
    let header = row![
        cover(model, Some(track), 64.0),
        column![
            provider_badge::full(badge),
            label(&track.title, size::TITLE, LabelTone::Normal),
            text(info).size(size::LEAD).wrapping(text::Wrapping::None),
        ]
        .spacing(gap::XS),
    ]
    .spacing(gap::SM)
    .align_y(Center);
    let panel = column![
        header,
        track_actions(model, track),
        catalog::related(model, track),
        editor(track)
    ]
    .spacing(gap::SM);
    form(model, List::Dialog(360.0).view(panel))
        .title("О треке")
        .max_width(690.0)
        .on_enter(Msg::Library(Library::Edit))
}

fn track_actions(model: &Model, track: &Track) -> View<'static> {
    let mut actions = Row::new().spacing(gap::SM);
    if !track.artist.is_empty() {
        actions = actions.push(
            icons::button(icons::ACCOUNT_MUSIC)
                .on_press(Msg::Navigate(Page::Artist(track.artist.clone()))),
        );
    }
    if !track.album.is_empty() {
        actions = actions.push(
            icons::button(icons::ALBUM).on_press(Msg::Navigate(Page::Album(
                track.album.clone(),
                track.artist.clone(),
            ))),
        );
    }
    actions = actions.push(Space::new().width(Fill)).push(
        icons::button(icons::PLAYLIST_PLUS)
            .on_press(Msg::Dialog(Some(Dialog::Add(Box::new(track.clone()))))),
    );
    if model
        .providers
        .find(&track.provider)
        .is_some_and(|p| p.capabilities().external_link)
    {
        actions = actions
            .push(icons::button(glyph::EXTERNAL_LINK).on_press(Msg::Library(Library::Original)));
    }
    if track.provider != crate::plugins::providers::LOCAL_LIBRARY && track.local_path.is_none() {
        actions =
            actions.push(icons::button(glyph::PAPERCLIP).on_press(Msg::Library(Library::Attach)));
    }
    if let Page::Playlist(id, _) = model.catalog.page {
        actions = actions.push(
            icons::button(icons::PLAYLIST_MINUS)
                .on_press(Msg::Library(Library::Unlink(id, track.id.clone()))),
        );
    }
    if track.local_path.is_some() {
        let remove = Dialog::Remove(Box::new(track.clone()));
        actions = actions.push(
            icons::button(glyph::TRASH)
                .variant(ButtonVariant::Danger)
                .on_press(Msg::Dialog(Some(remove))),
        );
    }
    actions.into()
}

fn editor(track: &Track) -> View<'_> {
    column![
        TextInput::new("Название", &track.title)
            .on_input(|s| Msg::Input(Field::Title, s))
            .on_submit(Msg::Library(Library::Edit)),
        TextInput::new("Исполнитель", &track.artist)
            .on_input(|s| Msg::Input(Field::Artist, s))
            .on_submit(Msg::Library(Library::Edit)),
        TextInput::new("Альбом", &track.album)
            .on_input(|s| Msg::Input(Field::Album, s))
            .on_submit(Msg::Library(Library::Edit)),
    ]
    .spacing(gap::SM)
    .into()
}
