use super::super::quality::Selection;
use super::*;
use iced::widget::column;
use uikit::widgets::Modal;

pub(super) fn show<'a>(model: &'a Model, dialog: &'a Dialog, radius: f32) -> View<'a> {
    let action = Msg::Library;
    let modal = match dialog {
        Dialog::Playlist => form(
            model,
            TextInput::new("Название", &model.playlist_name)
                .on_input(|s| Msg::Input(Field::Playlist, s))
                .on_submit(action(Library::Create)),
        )
        .title("Новый плейлист")
        .action("Создать", action(Library::Create)),
        Dialog::CopyPlaylist => form(
            model,
            column![
                muted("Список сохранится без повторов. Аудиофайлы можно скачать отдельно."),
                TextInput::new("Название плейлиста", &model.playlist_name)
                    .on_input(|s| Msg::Input(Field::Playlist, s))
                    .on_submit(action(Library::CopyPlaylist)),
            ]
            .spacing(gap::MD),
        )
        .title("Сохранить плейлист")
        .action("Сохранить", action(Library::CopyPlaylist)),
        Dialog::Link => link(model),
        Dialog::Quality(options) => quality(model, options),
        Dialog::Details(track) => form(model, details(model, track))
            .title("О треке")
            .max_width(620.0),
        Dialog::DeletePlaylist(id) => form(model, text("Треки останутся в медиатеке."))
            .title("Удалить плейлист?")
            .tone(Tone::Danger)
            .action("Удалить", action(Library::Delete(*id))),
        Dialog::Remove(track) => form(model, text(&track.title))
            .title("Удалить копию с устройства?")
            .tone(Tone::Danger)
            .action("Удалить", action(Library::Remove(track.id.clone()))),
        Dialog::Restore => form(
            model,
            text(
                "Резервная копия заменит текущую базу. После восстановления приложение закроется.",
            ),
        )
        .title("Восстановить медиатеку?")
        .tone(Tone::Caution)
        .action("Восстановить", action(Library::Restore)),
    };
    modal.rounded(radius).on_close(Msg::Dialog(None)).into()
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
    let body = column![
        muted(hint),
        TextInput::new("https://", &model.link)
            .on_input(|s| Msg::Input(Field::Link, s))
            .on_submit(add.clone()),
    ]
    .spacing(gap::MD);
    let modal = form(model, body).title("Добавить по ссылке");
    if model.providers.playlist_link(model.link.trim()).is_some() {
        return modal.action("Открыть плейлист", add);
    }
    modal
        .action("В медиатеку", add)
        .action("Скачать…", Msg::Library(Library::Link(true)))
}

fn quality<'a>(model: &'a Model, options: &Selection) -> Modal<'a, Msg> {
    let download = |label: String, index| {
        Button::new(
            row![
                text(label).size(size::TITLE).width(Fill),
                text("Скачать").size(size::BODY),
            ]
            .align_y(Center)
            .spacing(gap::SM),
        )
        .width(Fill)
        .on_press(Msg::Transfer(Transfer::Confirm(index)))
    };
    let mut list = Column::new().spacing(gap::SM);
    for (index, option) in options.common.iter().enumerate() {
        list = list.push(download(option.label(), Some(index)));
    }
    if options.len() > 1 || options.common.is_empty() {
        list = list.push(download("Исходный формат".into(), None));
    }
    let list = scrollable(list.padding(scrollbar::safe(0))).style(scrollbar::style());
    let body = column![
        text(format!("Выбрано треков · {}", options.len())),
        muted(
            "Нажимая «Скачать», я подтверждаю, что у меня есть разрешение на скачивание всех выбранных треков."
        ),
        container(list).max_height(260),
    ]
    .spacing(gap::MD);
    form(model, body).title("Формат и качество")
}

fn details<'a>(model: &'a Model, track: &'a Track) -> View<'a> {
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
    let mut panel = column![header, editor(track)].spacing(gap::MD);
    if track.provider != crate::plugins::providers::LOCAL_LIBRARY && track.local_path.is_none() {
        panel = panel.push(
            Button::secondary("Привязать свой аудиофайл").on_press(Msg::Library(Library::Attach)),
        );
    }
    if !model.catalog.playlists.is_empty() {
        let mut lists = Column::new().spacing(gap::XS);
        for (id, name) in &model.catalog.playlists {
            lists = lists.push(
                Button::secondary(name)
                    .width(Fill)
                    .on_press(Msg::Library(Library::Add(*id))),
            );
        }
        panel = panel
            .push(muted("Добавить в плейлист"))
            .push(container(scrollable(lists)).max_height(100));
    }
    if let Page::Playlist(id, _) = model.catalog.page {
        panel = panel.push(
            Button::neutral("Убрать из плейлиста")
                .on_press(Msg::Library(Library::Unlink(id, track.id.clone()))),
        );
    }
    if track.local_path.is_some() {
        let remove = Dialog::Remove(Box::new(track.clone()));
        panel =
            panel.push(Button::danger("Удалить с устройства").on_press(Msg::Dialog(Some(remove))));
    }
    container(scrollable(panel.padding(scrollbar::safe(0))).style(scrollbar::style()))
        .max_height(400)
        .into()
}

fn editor(track: &Track) -> View<'_> {
    let mut pages = Row::new().spacing(gap::SM);
    if !track.artist.is_empty() {
        pages = pages.push(
            Button::neutral("Исполнитель")
                .hug()
                .on_press(Msg::Navigate(Page::Artist(track.artist.clone()))),
        );
    }
    if !track.album.is_empty() {
        pages = pages.push(
            Button::neutral("Альбом")
                .hug()
                .on_press(Msg::Navigate(Page::Album(track.album.clone()))),
        );
    }
    column![
        pages,
        TextInput::new("Название", &track.title).on_input(|s| Msg::Input(Field::Title, s)),
        TextInput::new("Исполнитель", &track.artist).on_input(|s| Msg::Input(Field::Artist, s)),
        TextInput::new("Альбом", &track.album).on_input(|s| Msg::Input(Field::Album, s)),
        Button::primary("Сохранить").on_press(Msg::Library(Library::Edit)),
    ]
    .spacing(gap::MD)
    .into()
}
