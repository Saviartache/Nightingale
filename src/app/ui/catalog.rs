use super::*;
use iced::widget::column;

const ROW: f32 = 60.0;

pub(super) fn view(model: &Model) -> View<'_> {
    let mut body = column![header(model)].spacing(gap::MD);
    if !model.rows().is_empty() {
        body = body.push(tracks(model));
    } else if model.catalog.request.is_some() {
        body = body.push(muted("Загрузка…"));
    } else {
        body = body.push(empty(model));
    }
    body.height(Fill).into()
}

fn header(model: &Model) -> View<'_> {
    let page = &model.catalog.page;
    let label = match page {
        Page::Home => "Для вас",
        Page::Library => "Медиатека",
        Page::Favorites => "Избранное",
        Page::History => "Недавно слушали",
        Page::Downloaded => "Скачано",
        Page::Queue => "Очередь",
        Page::Service(id) | Page::PublicPlaylist(id, _) => {
            model.providers.find(id).map_or("Сервис", |p| p.name())
        }
        Page::Playlist(_, name) | Page::Artist(name) | Page::Album(name) => name,
        Page::Search(_) => "Результаты поиска",
        Page::Settings | Page::Downloads => unreachable!(),
    };
    let mut header = row![container(heading(label)).clip(true).width(Fill)]
        .spacing(gap::SM)
        .align_y(Center);
    if let Page::Playlist(id, _) = page {
        header = header.push(tool(
            glyph::TRASH,
            "Удалить плейлист",
            Msg::Dialog(Some(Dialog::DeletePlaylist(*id))),
        ));
    }
    if matches!(page, Page::Service(_) | Page::PublicPlaylist(..)) {
        let kind = if matches!(page, Page::Service(_)) {
            "Подборки"
        } else {
            "Публичный плейлист"
        };
        header = header.push(Badge::accent(kind));
        header = header.push(tool(
            glyph::REFRESH,
            "Обновить",
            Msg::Navigate(page.clone()),
        ));
    }
    if matches!(page, Page::PublicPlaylist(..)) && !model.rows().is_empty() {
        header = header.push(tool(
            glyph::SAVE,
            "Сохранить плейлист в медиатеке",
            Msg::Dialog(Some(Dialog::CopyPlaylist)),
        ));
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
    if !model.rows().is_empty() {
        header = header.push(
            Button::primary("Слушать")
                .hug()
                .on_press(Msg::Player(Player::Play(0))),
        );
    }
    header.into()
}

fn empty(model: &Model) -> View<'_> {
    let page = &model.catalog.page;
    let (label, detail) = match page {
        Page::Search(_) => (
            "Нет совпадений",
            "Попробуйте другое название трека или исполнителя.",
        ),
        Page::Playlist(..) => (
            "Плейлист пуст",
            "Откройте трек в медиатеке и выберите этот плейлист.",
        ),
        Page::Service(_) => (
            "Подборки пока недоступны",
            "Обновите список или найдите трек через поиск.",
        ),
        Page::PublicPlaylist(..) => (
            "Нет доступных треков",
            "Проверьте ссылку и убедитесь, что плейлист открыт для всех.",
        ),
        Page::Favorites => (
            "Пока нет избранного",
            "Отметьте трек звёздочкой, чтобы он появился здесь.",
        ),
        Page::Queue => ("Очередь пуста", "Добавьте треки кнопкой «+» в медиатеке."),
        Page::History => (
            "Нет прослушиваний",
            "Здесь появятся треки, которые вы слушали.",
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
        muted(detail)
    ]
    .align_x(Center)
    .spacing(gap::MD);
    if matches!(page, Page::Home | Page::Library) {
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
    } else if page == &Page::Downloaded {
        body = body.push(
            Button::primary("Добавить ссылку")
                .hug()
                .on_press(Msg::Dialog(Some(Dialog::Link))),
        );
    }
    container(body).center(Fill).into()
}

fn tracks(model: &Model) -> View<'_> {
    let rows = model.rows();
    let range = model.range();
    let spacer = |n: usize| Space::new().height(n as f32 * ROW);
    let mut list = Column::with_capacity(range.len() + 3).push(spacer(range.start));
    for i in range.clone() {
        list = list.push(track_row(model, i, &rows[i]));
    }
    list = list.push(spacer(rows.len() - range.end));
    if model.catalog.more {
        list = list.push(Button::secondary("Показать ещё").on_press(Msg::More));
    }
    scrollable(list.padding(scrollbar::safe(0)))
        .style(scrollbar::style())
        .id("songs")
        .height(Fill)
        .on_scroll(list_scroll(ROW))
        .into()
}

fn track_row<'a>(model: &'a Model, index: usize, track: &'a Track) -> View<'a> {
    let queue = model.catalog.page == Page::Queue;
    let playing = &model.player.queue;
    let current =
        playing.current().is_some_and(|t| t.id == track.id) && (!queue || playing.index == index);
    let play = Msg::Player(Player::Play(index));
    let duration = if track.duration_ms == 0 {
        "—".into()
    } else {
        time(track.duration_ms)
    };
    let format = model
        .providers
        .find(&track.provider)
        .and_then(|provider| provider.badge())
        .unwrap_or(&track.format);
    let mut line = row![
        Button::icon(icons::PLAY)
            .variant(selected(current))
            .on_press(play),
        cover(model, Some(track), 40.0),
        track_title(model, track, index),
        Badge::new(format),
        text(duration)
            .font(font::MONO)
            .size(size::LEAD)
            .width(54)
            .align_x(Center),
        Button::icon(icons::STAR)
            .variant(selected(track.favorite))
            .on_press(Msg::Library(Library::Favorite(index))),
    ];
    if model.can_download(track) {
        line = line.push(tool(
            glyph::DOWNLOAD,
            "Скачать",
            Msg::Transfer(Transfer::Queue(Some(index))),
        ));
    }
    let button = if queue {
        tool(
            glyph::MINUS,
            "Убрать из очереди",
            Msg::Player(Player::Remove(index)),
        )
    } else {
        tool(glyph::PLUS, "В очередь", Msg::Player(Player::Append(index)))
    };
    container(line.push(button).align_y(Center).spacing(gap::SM))
        .center_y(ROW)
        .into()
}

fn track_title<'a>(model: &'a Model, track: &'a Track, index: usize) -> View<'a> {
    let title = column![
        text(&track.title)
            .size(size::TITLE)
            .style(|theme: &iced::Theme| text::Style {
                color: Some(theme.palette().text),
            })
            .wrapping(text::Wrapping::None),
        muted(artist(model, track)).wrapping(text::Wrapping::None),
    ]
    .spacing(gap::XS);
    let content = row![
        container(title).clip(true).width(Fill),
        icon(glyph::INFO_CIRCLE).size(18),
    ]
    .align_y(Center)
    .spacing(gap::SM);
    Button::new(content)
        .height(46)
        .width(Fill)
        .on_press(Msg::Details(index))
        .build()
        .style(uikit::button::tab(false))
        .into()
}
