mod tracks;

use super::*;
use iced::widget::column;

pub(super) fn view(model: &Model) -> View<'_> {
    let mut body = column![header(model)].spacing(gap::MD);
    let catalog = &model.catalog;
    if let Page::Service(id)
    | Page::AccountLikes(id)
    | Page::AccountLists(id)
    | Page::PublicPlaylist(id, _) = catalog.page
        && model
            .providers
            .find(id)
            .is_some_and(|p| p.capabilities().account)
    {
        body = body.push(account::tabs(model, id));
    }
    if catalog.page == Page::Library && !catalog.playlists.is_empty() {
        body = body.push(playlists(model, &catalog.playlists, |id, name| {
            Page::Playlist(*id, name.to_owned())
        }));
    } else if let Page::AccountLists(provider) = catalog.page
        && !catalog.online_lists.is_empty()
    {
        body = body.push(playlists(model, &catalog.online_lists, |id, _| {
            Page::PublicPlaylist(provider, id.clone())
        }));
    } else if !model.rows().is_empty() || catalog.more {
        body = body.push(tracks::list(model));
    } else if model.catalog.request.is_some() {
        body = body.push(muted("Загружаем музыку…"));
    } else {
        body = body.push(empty(model));
    }
    body.height(Fill).into()
}

fn header(model: &Model) -> View<'_> {
    let page = &model.catalog.page;
    let label = match page {
        Page::Home => "Всё",
        Page::Library => "Мои плейлисты",
        Page::Favorites => "Избранное",
        Page::History => "Недавно слушали",
        Page::Downloaded => "Скачано",
        Page::Queue => "Очередь",
        Page::Service(id)
        | Page::AccountLikes(id)
        | Page::AccountLists(id)
        | Page::PublicPlaylist(id, _) => {
            model.providers.find(id).map_or("Сервис", |p| p.name())
        }
        Page::Playlist(_, name) | Page::Artist(name) | Page::Album(name) => name,
        Page::Search(_) => "Результаты поиска",
        Page::Settings | Page::Downloads => unreachable!(),
    };
    let mut header = row![ellipsis::label(label, size::DISPLAY, LabelTone::Normal)]
        .spacing(gap::SM)
        .align_y(Center);
    if page == &Page::Library {
        header = header.push(
            Button::primary("Новый плейлист")
                .hug()
                .on_press(Msg::Dialog(Some(Dialog::Playlist))),
        );
    }
    if let Page::Playlist(id, _) = page {
        header = header.push(tool(
            glyph::TRASH,
            Msg::Dialog(Some(Dialog::DeletePlaylist(*id))),
        ));
    }
    if matches!(
        page,
        Page::Service(_)
            | Page::PublicPlaylist(..)
            | Page::AccountLists(_)
            | Page::AccountLikes(_)
            | Page::Search(_)
    ) {
        header = header.push(tool(glyph::REFRESH, Msg::Navigate(page.clone())));
    }
    if page == &Page::Queue && !model.rows().is_empty() {
        let queue = &model.player.queue;
        header = header
            .push(Badge::accent(format!(
                "{} / {}",
                queue.rank() + 1,
                queue.tracks.len()
            )))
            .push(
                Button::neutral("Очистить")
                    .hug()
                    .on_press(Msg::Player(Player::Clear)),
            );
    }
    if matches!(
        page,
        Page::PublicPlaylist(..) | Page::AccountLikes(_) | Page::Queue
    ) && !model.rows().is_empty()
    {
        header = header.push(
            Button::secondary("В плейлист")
                .hug()
                .on_press(Msg::Dialog(Some(Dialog::CopyPlaylist))),
        );
    }
    if matches!(
        page,
        Page::Album(_) | Page::Playlist(..) | Page::PublicPlaylist(..) | Page::Queue
    ) && model.rows().iter().any(|t| model.can_download(t))
    {
        header = header.push(
            Button::secondary("Скачать доступные")
                .hug()
                .on_press(Msg::Transfer(Transfer::Queue(None))),
        );
    }
    if !model.rows().is_empty() && page != &Page::Queue {
        header = header.push(
            Button::primary("Слушать")
                .hug()
                .on_press(Msg::Player(Player::Play(0))),
        );
    }
    header.into()
}

fn playlists<'a, Id>(
    model: &Model,
    entries: &'a [(Id, String)],
    page: impl Fn(&Id, &str) -> Page,
) -> View<'a> {
    let range = model.range_for(entries.len());
    let spacer = |n: usize| Space::new().height(n as f32 * TRACK_ROW);
    let mut list = Column::with_capacity(range.len() + 2).push(spacer(range.start));
    for (id, name) in &entries[range.clone()] {
        let entry = row![
            icon(icons::PLAYLIST_MUSIC).size(font::ICON_SIZE),
            label(name, size::TITLE, LabelTone::Normal),
            icon(icons::PLAY).size(font::ICON_SIZE),
        ]
        .spacing(gap::MD)
        .align_y(Center);
        let open = Button::new(entry)
            .variant(ButtonVariant::Neutral)
            .width(Fill)
            .height(TRACK_ROW - gap::SM)
            .on_press(Msg::Navigate(page(id, name)));
        list = list.push(container(open).center_y(TRACK_ROW));
    }
    list = list.push(spacer(entries.len() - range.end));
    scrollable(list.padding(scrollbar::safe(0)))
        .id("songs")
        .height(Fill)
        .style(scrollbar::style())
        .on_scroll(list_scroll(TRACK_ROW))
        .into()
}

fn empty(model: &Model) -> View<'_> {
    let page = &model.catalog.page;
    let (label, detail) = match page {
        Page::Search(_) => (
            "Нет совпадений",
            "Попробуйте другое название трека или исполнителя.",
        ),
        Page::Library => (
            "Плейлистов пока нет",
            "Создайте первый плейлист или нажмите «Добавить» рядом с треком.",
        ),
        Page::Playlist(..) => (
            "Плейлист пуст",
            "Нажмите «Добавить» рядом с треком и выберите этот плейлист.",
        ),
        Page::AccountLists(_) => (
            "Нет плейлистов",
            "У этого аккаунта пока нет доступных плейлистов.",
        ),
        Page::AccountLikes(_) => (
            "Нет отметок",
            "Здесь появятся понравившиеся записи из аккаунта.",
        ),
        Page::Service(_) => (
            "Подборки пока недоступны",
            "Обновите список или найдите трек через поиск.",
        ),
        Page::PublicPlaylist(..) => (
            "Нет доступных треков",
            "Проверьте ссылку и доступ к плейлисту.",
        ),
        Page::Favorites => (
            "Пока нет избранного",
            "Здесь собираются отмеченные, добавленные в плейлисты и сохранённые на устройстве треки.",
        ),
        Page::Queue => (
            "Очередь пуста",
            "Запустите музыку или добавьте треки в очередь кнопкой «+».",
        ),
        Page::History if !model.config.record_history => (
            "История выключена",
            "Включите запись истории в настройках воспроизведения.",
        ),
        Page::History => (
            "Нет прослушиваний",
            "Здесь появятся треки, которые вы слушали.",
        ),
        Page::Downloaded if model.providers.remote().next().is_none() => (
            "Скачанной музыки пока нет",
            "Включите провайдер в настройках, чтобы скачивать музыку.",
        ),
        Page::Downloaded => (
            "Скачанной музыки пока нет",
            "Нажмите кнопку загрузки рядом с треком или добавьте ссылку.",
        ),
        _ => (
            "С чего начнём?",
            "Перетащите музыку в окно или выберите файлы на устройстве.",
        ),
    };
    let mut body = column![
        icon(icons::MUSIC_NOTE).size(64),
        heading(label),
        muted(detail).align_x(Center)
    ]
    .align_x(Center)
    .spacing(gap::MD);
    if matches!(page, Page::Home) {
        let mut actions = row![
            Button::primary("Выбрать файлы")
                .hug()
                .on_press(Msg::Library(Library::Pick)),
        ];
        if let Some(service) = model.providers.services().next() {
            actions = actions.push(
                Button::secondary(service.name())
                    .hug()
                    .on_press(Msg::Navigate(Page::Service(service.id()))),
            );
        }
        body = body.push(actions.spacing(gap::SM));
    } else if page == &Page::Downloaded && model.providers.remote().next().is_some() {
        body = body.push(
            Button::primary("Добавить ссылку")
                .hug()
                .on_press(Msg::Dialog(Some(Dialog::Link))),
        );
    }
    container(body).center(Fill).into()
}
