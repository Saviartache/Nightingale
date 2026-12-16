mod discovery;
mod filters;
mod loading;
mod tracks;

#[cfg(all(test, feature = "desktop-test"))]
#[path = "../../../tests/app/catalog/toolbar.rs"]
mod tests;

use super::*;
use crate::plugins::providers::CatalogKind;
pub(super) use discovery::{related, search_kind};
pub(super) use filters::artists;
use iced::widget::column;
use uikit::control::CONTROL_HEIGHT;

const COVER: f32 = 40.0;
const DURATION_WIDTH: f32 = 48.0;
const TRACK_CONTENT_HEIGHT: f32 = 50.0;
// Track controls are centered beside a taller, two-line title.
const TRACK_GAP: f32 = gap::SM - (TRACK_CONTENT_HEIGHT - CONTROL_HEIGHT) / 2.0;

pub(super) fn view(model: &Model) -> View<'_> {
    let catalog = &model.catalog;
    let (content, content_gap) = if catalog.page == Page::Library && !catalog.playlists.is_empty() {
        (playlists(model), gap::SM)
    } else if !catalog.items.is_empty() && !catalog.show_tracks {
        (discovery::items(model), gap::SM)
    } else if model.row_count() > 0 || catalog.more || catalog.remote_page.is_some() {
        (tracks::list(model), TRACK_GAP)
    } else if catalog.show_loading {
        (loading::rows(6), TRACK_GAP)
    } else {
        (empty(model), gap::SM)
    };
    let header = header(model);
    let has_filters = catalog.page.filterable();
    let toolbar = if has_filters {
        column![header, filters::bar(model)].spacing(gap::SM).into()
    } else {
        header
    };
    column![toolbar, content]
        .spacing(if has_filters { gap::SM } else { content_gap })
        .height(Fill)
        .into()
}

fn title(model: &Model) -> &str {
    match &model.catalog.page {
        Page::Home => "Всё",
        Page::Library => "Мои плейлисты",
        Page::Favorites => "Избранное",
        Page::History => "Недавно слушали",
        Page::Downloaded => "Скачано",
        Page::Queue => "Очередь",
        Page::Service(id) | Page::PublicPlaylist(id, _) => {
            model.providers.find(id).map_or("Сервис", |p| p.name())
        }
        Page::Playlist(_, name)
        | Page::Smart(_, name)
        | Page::Artist(name)
        | Page::Album(name, _) => name,
        Page::Browse(id, item) if item.title.is_empty() => {
            model.providers.find(id).map_or("Каталог", |p| p.name())
        }
        Page::Browse(_, item) => &item.title,
        Page::Search(query) => match query.scope.kind {
            Some(CatalogKind::Artist) => "Артисты",
            Some(CatalogKind::Album) => "Альбомы",
            None => "Результаты поиска",
        },
        Page::Settings | Page::Downloads => unreachable!(),
    }
}

fn page_heading(model: &Model) -> View<'_> {
    let page = &model.catalog.page;
    let (size, subtitle) = match page {
        Page::Browse(_, item) if !item.subtitle.is_empty() => (
            size::TITLE,
            Some(label(&item.subtitle, size::LEAD, LabelTone::Muted)),
        ),
        _ => (size::DISPLAY, None),
    };
    let heading = match page {
        Page::Artist(name) => artist_link(name.trim(), size, LabelTone::Normal),
        Page::Browse(_, item) if item.kind == CatalogKind::Artist && !item.title.is_empty() => {
            artist_link(item.title.trim(), size, LabelTone::Normal)
        }
        _ => label(title(model), size, LabelTone::Normal),
    };
    column![heading, subtitle].width(Fill).into()
}

fn header(model: &Model) -> View<'_> {
    let page = &model.catalog.page;
    let back = (!model.catalog.parents.is_empty()).then(|| tool(glyph::ARROW_LEFT, Msg::Back));
    let mut header = row![back, page_heading(model)]
        .height(CONTROL_HEIGHT)
        .spacing(gap::SM)
        .align_y(Center);
    if page == &Page::Library {
        header = header.push(
            icons::button(icons::PLAYLIST_PLUS)
                .variant(ButtonVariant::Primary)
                .on_press(Msg::Dialog(Some(Dialog::Playlist))),
        );
    }
    if page.filterable() {
        header = header.push(filters::summary(model));
    }
    let delete = match page {
        Page::Playlist(id, _) | Page::Smart(id, _) => Some(Dialog::DeletePlaylist(*id)),
        Page::History if !model.rows().is_empty() => Some(Dialog::ClearHistory),
        _ => None,
    };
    if let Some(dialog) = delete {
        header = header.push(tool(glyph::TRASH, Msg::Dialog(Some(dialog))));
    }
    if matches!(
        page,
        Page::Service(_) | Page::PublicPlaylist(..) | Page::Search(_) | Page::Browse(..)
    ) {
        header = header.push(tool(glyph::REFRESH, Msg::Refresh));
    }
    if model.catalog.more && model.catalog.remote_page.is_some() {
        header = header.push(
            icons::button(glyph::CHEVRON_DOWN)
                .variant(ButtonVariant::Neutral)
                .on_press_maybe(model.catalog.request.is_none().then_some(Msg::More)),
        );
    }
    if page == &Page::Queue {
        header = header.push(queue_controls(model));
    }
    if let Page::Browse(id, item) = page {
        header = header.push(discovery::summary(model, id, item));
    }
    if model.row_count() > 0 && (model.catalog.items.is_empty() || model.catalog.show_tracks) {
        header = header.push(track_actions(model));
    }
    header.into()
}

fn queue_controls(model: &Model) -> View<'_> {
    let mut actions = Row::new().align_y(Center).spacing(gap::SM);
    if model.player.searching() {
        actions = actions.push(Badge::accent("Подбор…"));
    }
    actions = actions.push(settings::smart_toggle(model));
    let queue = &model.player.queue;
    if !queue.tracks.is_empty() {
        actions = actions
            .push(Badge::accent(format!(
                "{} / {}",
                queue.rank() + 1,
                queue.tracks.len()
            )))
            .push(
                icons::button(icons::PLAYLIST_REMOVE)
                    .variant(ButtonVariant::Neutral)
                    .on_press(Msg::Player(Player::Clear)),
            );
    }
    actions.into()
}

fn track_actions(model: &Model) -> View<'_> {
    let page = &model.catalog.page;
    let mut actions = Row::new().align_y(Center).spacing(gap::SM);
    if page.is_album() {
        actions = actions.push(discovery::album_actions());
    } else if matches!(
        page,
        Page::PublicPlaylist(..) | Page::Smart(..) | Page::Queue
    ) {
        actions = actions
            .push(icons::button(glyph::SAVE).on_press(Msg::Dialog(Some(Dialog::CopyPlaylist))));
    }
    if (page.is_album()
        || matches!(
            page,
            Page::Playlist(..) | Page::Smart(..) | Page::PublicPlaylist(..) | Page::Queue
        ))
        && model
            .catalog
            .filters
            .downloadable
            .unwrap_or_else(|| model.ordered_rows().any(|t| model.can_download(t)))
    {
        actions = actions
            .push(icons::button(glyph::DOWNLOAD).on_press(Msg::Transfer(Transfer::Queue(None))));
    }
    if page != &Page::Queue
        && let Some(rank) = model
            .ordered_rows()
            .position(|track| !model.providers.external_only(track))
    {
        actions = actions.push(
            icons::button(icons::PLAY)
                .variant(ButtonVariant::Primary)
                .on_press(Msg::Player(Player::Play(model.row_slot(rank)))),
        );
    }
    actions.into()
}

fn playlists(model: &Model) -> View<'_> {
    let entries = &model.catalog.playlists;
    let range = model.range_for(entries.len());
    let mut list = viewport::rows(model, &range, TRACK_ROW);
    for (id, name) in &entries[range.clone()] {
        let page = model.catalog.playlist_page(*id, name);
        let entry = row![
            icons::mark(icons::PLAYLIST_MUSIC, font::ICON_SIZE),
            label(name, size::TITLE, LabelTone::Normal),
            matches!(page, Page::Smart(..)).then(|| Badge::accent("Смарт")),
            icons::mark(icons::PLAY, font::ICON_SIZE),
        ]
        .spacing(gap::MD)
        .align_y(Center);
        let open = Button::new(entry)
            .variant(ButtonVariant::Neutral)
            .width(Fill)
            .height(TRACK_ROW - gap::SM)
            .on_press(Msg::Navigate(page));
        list = list.push(container(open).height(TRACK_ROW));
    }
    list = list.push(Space::new().height((entries.len() - range.end) as f32 * TRACK_ROW));
    List::Catalog.view(list)
}

fn empty(model: &Model) -> View<'_> {
    let page = &model.catalog.page;
    let saved_links = matches!(page, Page::Service(id) if model.providers.find(id)
        .is_some_and(|p| !p.capabilities().recommendations));
    let (label, detail) = match page {
        _ if page.filterable() && !model.rows().is_empty() => {
            ("Нет совпадений", "Измените запрос или сбросьте фильтры.")
        }
        Page::Smart(..) => (
            "Нет подходящих треков",
            "Треки появятся, когда будут соответствовать условиям смарт-плейлиста.",
        ),
        Page::Browse(..) => (
            "Нет доступных записей",
            "Проверьте доступ к сервису или обновите страницу.",
        ),
        Page::Search(query)
            if query.scope.kind.is_none()
                && query
                    .scope
                    .provider
                    .and_then(|id| model.providers.find(id))
                    .is_some_and(|p| {
                        p.capabilities().external_link && !p.capabilities().search
                    }) =>
        {
            (
                "Среди сохранённых треков совпадений нет",
                "Попробуйте другое название трека или исполнителя.",
            )
        }
        Page::Search(query)
            if query
                .scope
                .provider
                .and_then(|id| model.providers.find(id))
                .is_some_and(|p| !query.scope.supported_by(p.capabilities())) =>
        {
            (
                "Сервис не поддерживает этот тип поиска",
                "Выберите другой тип поиска или смените сервис.",
            )
        }
        Page::Search(_) => (
            "Нет совпадений",
            "Попробуйте другое название трека или исполнителя.",
        ),
        Page::Library => (
            "Плейлистов пока нет",
            "Чтобы создать плейлист, нажмите на значок списка с плюсом в заголовке.",
        ),
        Page::Playlist(..) => (
            "Плейлист пуст",
            "Нажмите на значок списка с плюсом рядом с треком и выберите этот плейлист.",
        ),
        Page::Service(_) if saved_links => (
            "Сохранённых записей пока нет",
            "Найдите трек по названию или исполнителю.",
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
            "Нажмите кнопку загрузки рядом с треком.",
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
        let mut actions = row![file_picker()];
        if let Some(service) = model.providers.services().next() {
            let button = service
                .icon()
                .map_or_else(|| Button::secondary(service.name()).hug(), icons::button);
            actions = actions.push(button.on_press(Msg::Navigate(Page::Service(service.id()))));
        }
        body = body.push(actions.spacing(gap::SM));
    } else if page == &Page::Downloaded || saved_links {
        body = body.push(link_button(model, ButtonVariant::Primary));
    }
    container(body).center(Fill).into()
}
