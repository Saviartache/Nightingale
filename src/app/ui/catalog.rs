mod discovery;
mod filters;
mod tracks;

#[cfg(all(test, feature = "desktop-test"))]
#[path = "../../../tests/app/catalog/toolbar.rs"]
mod tests;

use super::*;
use crate::plugins::providers::CatalogKind;
pub(super) use discovery::{related, search_kind};
pub(super) use filters::artists;
use uikit::control::CONTROL_HEIGHT;
use uikit::widget::column;

const COVER: f32 = 40.0;
const DURATION_WIDTH: f32 = 48.0;
const TRACK_CONTENT_HEIGHT: f32 = 50.0;

pub(super) fn view(model: &Model) -> View<'_> {
    let catalog = &model.catalog;
    let content = if catalog.page == Page::Library && !catalog.playlists.is_empty() {
        playlists(model)
    } else if !catalog.items.is_empty() && !catalog.show_tracks {
        discovery::items(model)
    } else if model.row_count() > 0 || catalog.more || catalog.remote_page.is_some() {
        tracks::list(model)
    } else if catalog.show_loading {
        loading_rows(6)
    } else {
        empty(model)
    };
    let header = header(model);
    let toolbar = if catalog.page.filterable() {
        column![header, filters::bar(model)].spacing(gap::SM).into()
    } else {
        header
    };
    column![toolbar, content]
        .spacing(gap::SM)
        .height(Fill)
        .into()
}

fn title(model: &Model) -> &str {
    let lang = model.config.language;
    match &model.catalog.page {
        Page::Home => lang.all(),
        Page::Library => lang.my_playlists(),
        Page::Favorites => lang.favorites(),
        Page::History => lang.recently_played(),
        Page::Downloaded => lang.downloaded(),
        Page::Queue => lang.queue(),
        Page::Service(id) | Page::PublicPlaylist(id, _) => model
            .providers
            .find(id)
            .map_or(lang.service(), |p| lang.provider(p.name())),
        Page::Playlist(_, name)
        | Page::Smart(_, name)
        | Page::Artist(name)
        | Page::Album(name, _) => name,
        Page::Browse(id, item) if item.title.is_empty() => model
            .providers
            .find(id)
            .map_or(lang.catalog(), |p| lang.provider(p.name())),
        Page::Browse(_, item) => &item.title,
        Page::Search(query) => match query.scope.kind {
            Some(CatalogKind::Artist) => lang.artists(),
            Some(CatalogKind::Album) => lang.albums(),
            None => lang.results(),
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

fn loading_rows(count: usize) -> View<'static> {
    uikit::widgets::SkeletonRows::new(count, TRACK_ROW)
        .gap(TRACK_ROW - TRACK_CONTENT_HEIGHT)
        .leading(COVER)
        .trailing(DURATION_WIDTH, 6)
        .into()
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
        actions = actions.push(Badge::accent(model.config.language.picking()));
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
        actions = actions.push(discovery::album_actions(model.config.language));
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
    let rows = entries[range.clone()].iter().map(|(id, name)| {
        let page = model.catalog.playlist_page(*id, name);
        let entry = row![
            icons::mark(icons::PLAYLIST_MUSIC, font::ICON_SIZE),
            label(name, size::TITLE, LabelTone::Normal),
            matches!(page, Page::Smart(..)).then(|| Badge::accent(model.config.language.smart())),
            icons::mark(icons::PLAY, font::ICON_SIZE),
        ]
        .spacing(gap::MD)
        .align_y(Center);
        let open = Button::new(entry)
            .variant(ButtonVariant::Neutral)
            .width(Fill)
            .height(TRACK_ROW - gap::SM)
            .on_press(Msg::Navigate(page));
        container(open).height(TRACK_ROW)
    });
    let list = viewport::rows(model, &range, entries.len(), TRACK_ROW, rows);
    ScrollList::panel(list).id("songs").into()
}

fn empty(model: &Model) -> View<'_> {
    let lang = model.config.language;
    let page = &model.catalog.page;
    let saved_links = matches!(page, Page::Service(id) if model.providers.find(id)
        .is_some_and(|p| !p.capabilities().recommendations));
    let (label, detail) = match page {
        _ if page.filterable() && !model.rows().is_empty() => {
            (lang.no_matches(), lang.change_filters())
        }
        Page::Smart(..) => (lang.no_matching_tracks(), lang.smart_hint()),
        Page::Browse(..) => (lang.no_entries(), lang.check_service()),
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
            (lang.no_saved_matches(), lang.try_title())
        }
        Page::Search(query)
            if query
                .scope
                .provider
                .and_then(|id| model.providers.find(id))
                .is_some_and(|p| !query.scope.supported_by(p.capabilities())) =>
        {
            (lang.unsupported_search(), lang.change_search())
        }
        Page::Search(_) => (lang.no_matches(), lang.try_title()),
        Page::Library => (lang.no_playlists(), lang.create_hint()),
        Page::Playlist(..) => (lang.empty_playlist(), lang.playlist_hint()),
        Page::Service(_) if saved_links => (lang.no_saved(), lang.search_hint()),
        Page::Service(_) => (lang.no_picks(), lang.refresh_hint()),
        Page::PublicPlaylist(..) => (lang.no_tracks(), lang.check_playlist()),
        Page::Favorites => (lang.no_favorites(), lang.favorites_hint()),
        Page::Queue => (lang.empty_queue(), lang.queue_hint()),
        Page::History if !model.config.record_history => {
            (lang.history_disabled(), lang.history_settings())
        }
        Page::History => (lang.no_history(), lang.history_hint()),
        Page::Downloaded if model.providers.remote().next().is_none() => {
            (lang.no_downloaded(), lang.enable_downloads())
        }
        Page::Downloaded => (lang.no_downloaded(), lang.download_hint()),
        _ => (lang.get_started(), lang.import_hint()),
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
            let button = service.icon().map_or_else(
                || Button::secondary(lang.provider(service.name())).hug(),
                icons::button,
            );
            actions = actions.push(button.on_press(Msg::Navigate(Page::Service(service.id()))));
        }
        body = body.push(actions.spacing(gap::SM));
    } else if page == &Page::Downloaded || saved_links {
        body = body.push(link_button(model, ButtonVariant::Primary));
    }
    container(body).center(Fill).into()
}
