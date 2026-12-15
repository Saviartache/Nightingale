use super::super::quality::Selection;
use super::*;
use iced::widget::column;
use std::sync::Arc;
use uikit::widgets::Modal;

pub(super) fn show<'a>(model: &'a Model, dialog: &'a Dialog, radius: f32) -> View<'a> {
    let action = Msg::Library;
    let modal = match dialog {
        Dialog::Playlist => form(
            model,
            TextInput::new("Название", &model.playlist_name)
                .id("playlist-name")
                .on_input(|s| Msg::Input(Field::Playlist, s))
                .on_submit(action(Library::Create)),
        )
        .title("Новый плейлист")
        .on_enter(action(Library::Create)),
        Dialog::Add(track) => add(model, track),
        Dialog::CopyPlaylist => form(
            model,
            column![
                muted("Список сохранится без повторов. Аудиофайлы можно скачать отдельно."),
                TextInput::new("Название плейлиста", &model.playlist_name)
                    .id("playlist-name")
                    .on_input(|s| Msg::Input(Field::Playlist, s))
                    .on_submit(action(Library::CopyPlaylist)),
            ]
            .spacing(gap::MD),
        )
        .title("Сохранить плейлист")
        .on_enter(action(Library::CopyPlaylist)),
        Dialog::Link => link(model),
        Dialog::Quality(options, choice) => quality(model, options, *choice),
        Dialog::Details(track) => details(model, track),
        Dialog::DeletePlaylist(id) => form(model, text("Файлы и отметки избранного сохранятся."))
            .title("Удалить плейлист?")
            .tone(Tone::Danger)
            .on_enter(action(Library::Delete(*id))),
        Dialog::ClearHistory => form(model, text("Треки, избранное и очередь сохранятся."))
            .title("Очистить историю прослушиваний?")
            .tone(Tone::Danger)
            .on_enter(action(Library::ClearHistory)),
        Dialog::Remove(track) => form(model, text(&track.title))
            .title("Удалить копию с устройства?")
            .tone(Tone::Danger)
            .on_enter(action(Library::Remove(track.id.clone()))),
        Dialog::Restore => form(
            model,
            text(
                "Резервная копия заменит текущую базу. После восстановления приложение закроется.",
            ),
        )
        .title("Восстановить медиатеку?")
        .tone(Tone::Caution)
        .on_enter(action(Library::Restore)),
    };
    modal.rounded(radius).on_close(Msg::Dialog(None)).into()
}

fn add<'a>(model: &'a Model, track: &'a Track) -> Modal<'a, Msg> {
    let mut body = column![label(&track.title, size::TITLE, LabelTone::Normal)].spacing(gap::MD);
    if !model.catalog.playlists.is_empty() {
        let lists = model.catalog.playlists.iter().map(|(id, name)| {
            Button::new(label(name, size::TITLE, LabelTone::Normal))
                .variant(ButtonVariant::Neutral)
                .width(Fill)
                .on_press(Msg::Library(Library::Add(*id)))
                .into()
        });
        let list = Column::with_children(lists)
            .padding(scrollbar::safe(0))
            .spacing(gap::XS);
        body = body.push(container(scrollable(list).style(scrollbar::style())).max_height(190));
    }
    let create = Msg::Library(Library::Create);
    let field = TextInput::new("Новый плейлист", &model.playlist_name)
        .id("playlist-name")
        .on_input(|s| Msg::Input(Field::Playlist, s))
        .on_submit(create.clone());
    form(model, body.push(muted("Создать и добавить")).push(field))
        .title("Добавить в плейлист")
        .on_enter(create)
}

fn form<'a>(model: &'a Model, content: impl Into<View<'a>>) -> Modal<'a, Msg> {
    let mut body = Column::new().push(content).spacing(gap::MD);
    if let Some((true, reason)) = &model.notice {
        body = body.push(notice(true, reason));
    }
    Modal::new(body)
}

fn link(model: &Model) -> Modal<'_, Msg> {
    let add = Msg::Library(Library::Link(false));
    let files = model
        .providers
        .remote()
        .any(|p| p.capabilities().file_links);
    let services = model
        .providers
        .remote()
        .any(|p| !p.capabilities().file_links);
    let hint = match (files, services) {
        (true, true) => {
            "Вставьте ссылку на трек, открытый плейлист или аудиофайл по HTTPS без параметров."
        }
        (true, false) => "Вставьте прямую HTTPS-ссылку на аудиофайл без параметров.",
        (false, true) => "Вставьте ссылку на трек или открытый плейлист подключённого сервиса.",
        (false, false) => "Включите провайдер в настройках, чтобы добавлять ссылки.",
    };
    let playlist = model.providers.playlist_link(model.link.trim()).is_some();
    let input = row![
        TextInput::new("https://", &model.link)
            .id("track-link")
            .on_input(|s| Msg::Input(Field::Link, s))
            .on_submit(add.clone())
            .width(Fill),
        (!playlist)
            .then(|| Button::icon(glyph::DOWNLOAD).on_press(Msg::Library(Library::Link(true)))),
    ]
    .spacing(gap::SM);
    let title = if playlist {
        "Открыть плейлист"
    } else {
        "Добавить в плейлист по ссылке"
    };
    form(model, column![muted(hint), input].spacing(gap::MD))
        .title(title)
        .on_enter(add)
}

fn quality<'a>(
    model: &'a Model,
    options: &Arc<Selection>,
    choice: Option<usize>,
) -> Modal<'a, Msg> {
    let download = |label: String, index| {
        Button::new(text(label).size(size::TITLE).width(Fill))
            .variant(selected(choice == index))
            .width(Fill)
            .on_press(Msg::Dialog(Some(Dialog::Quality(options.clone(), index))))
    };
    let mut list = column![download("Лучшее доступное качество".into(), None)].spacing(gap::SM);
    for (index, option) in options.common.iter().enumerate() {
        list = list.push(download(option.label(), Some(index)));
    }
    let list = scrollable(list.padding(scrollbar::safe(0))).style(scrollbar::style());
    let body = column![
        text(format!("Выбрано треков · {}", options.len())),
        muted(
            "Нажимая Enter, я подтверждаю, что у меня есть разрешение на скачивание выбранных треков."
        ),
        container(list).max_height(260),
    ]
    .spacing(gap::MD);
    form(model, body)
        .title("Скачать · формат и качество")
        .on_enter(Msg::Transfer(Transfer::Confirm(choice)))
}

fn details<'a>(model: &'a Model, track: &'a Track) -> Modal<'a, Msg> {
    let label = model
        .providers
        .find(&track.provider)
        .map_or("—", |p| p.name());
    let info = format!(
        "{}   {}   {}",
        track.format,
        track.quality,
        time(track.duration_ms)
    );
    let header = row![
        cover(model, Some(track), 64.0),
        column![
            Badge::accent(label),
            text(&track.title).size(size::TITLE),
            text(info).size(size::LEAD),
        ]
        .spacing(gap::XS),
    ]
    .spacing(gap::LG)
    .align_y(Center);
    let panel = column![header, track_actions(model, track), editor(track)]
        .spacing(gap::MD)
        .padding(scrollbar::safe(0));
    let panel = scrollable(panel).style(scrollbar::style());
    form(model, container(panel).max_height(360))
        .title("О треке · сохранить изменения")
        .max_width(690.0)
        .on_enter(Msg::Library(Library::Edit))
}

fn track_actions(model: &Model, track: &Track) -> View<'static> {
    let mut actions = Row::new().spacing(gap::SM);
    if !track.artist.is_empty() {
        actions = actions.push(
            Button::icon(icons::ACCOUNT_MUSIC)
                .on_press(Msg::Navigate(Page::Artist(track.artist.clone()))),
        );
    }
    if !track.album.is_empty() {
        actions = actions.push(
            Button::icon(icons::ALBUM).on_press(Msg::Navigate(Page::Album(track.album.clone()))),
        );
    }
    actions = actions.push(Space::new().width(Fill)).push(
        Button::icon(icons::PLAYLIST_PLUS)
            .on_press(Msg::Dialog(Some(Dialog::Add(Box::new(track.clone()))))),
    );
    if model
        .providers
        .find(&track.provider)
        .is_some_and(|p| p.capabilities().external_link)
    {
        actions = actions
            .push(Button::icon(glyph::EXTERNAL_LINK).on_press(Msg::Library(Library::Original)));
    }
    if track.provider != crate::plugins::providers::LOCAL_LIBRARY && track.local_path.is_none() {
        actions =
            actions.push(Button::icon(glyph::PAPERCLIP).on_press(Msg::Library(Library::Attach)));
    }
    if let Page::Playlist(id, _) = model.catalog.page {
        actions = actions.push(
            Button::icon(icons::PLAYLIST_MINUS)
                .on_press(Msg::Library(Library::Unlink(id, track.id.clone()))),
        );
    }
    if track.local_path.is_some() {
        let remove = Dialog::Remove(Box::new(track.clone()));
        actions = actions.push(
            Button::icon(glyph::TRASH)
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
    .spacing(gap::MD)
    .into()
}
