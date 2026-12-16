use super::*;
use crate::app::RemotePage;
use crate::platform::MediaKey;
use uikit::widget::{sensor, tooltip};
use uikit::widgets::media::tracks::{Track as TrackRow, action};

const LOADING_ROWS: usize = 3;

pub(super) fn list(model: &Model) -> View<'_> {
    let rows = model.rows();
    let range = model.range();
    let entries = range.clone().map(|rank| {
        let index = model.row_slot(rank);
        track_row(model, index, &rows[index])
    });
    let list = viewport::rows(model, &range, model.row_count(), TRACK_ROW, entries);
    finish(model, list)
}

pub(super) fn finish<'a>(model: &'a Model, mut list: Column<'a, Msg>) -> View<'a> {
    let catalog = &model.catalog;
    if catalog.show_loading {
        list = list.push(loading_rows(LOADING_ROWS));
    } else if catalog.request.is_none() {
        if let Some(page) = catalog.remote_page {
            list = list.push(remote_footer(model, page));
        } else if catalog.more {
            let more = icons::button(glyph::CHEVRON_DOWN)
                .variant(ButtonVariant::Neutral)
                .on_press(Msg::More);
            list = list.push(container(more).center_x(Fill));
        }
    }
    ScrollList::panel(list).id("songs").into()
}

fn remote_footer(model: &Model, page: RemotePage) -> View<'static> {
    let ticket = model.catalog.generation;
    match page {
        RemotePage::Next(_) => sensor(loading_rows(LOADING_ROWS))
            .key((ticket, page))
            .anticipate(TRACK_ROW)
            .on_show(move |_| Msg::MoreRemote(ticket, page))
            .into(),
        RemotePage::Retry(_) => {
            let retry = icons::button(glyph::REFRESH).on_press(Msg::MoreRemote(ticket, page));
            let lang = model.config.language;
            let names = model.catalog.search.retry_names(&model.providers, lang);
            let action = retry.hint(
                text(format!("{} · {names}", lang.retry_search())),
                tooltip::Position::Top,
            );
            container(action).center_x(Fill).into()
        }
    }
}

fn track_row<'a>(model: &'a Model, index: usize, track: &'a Track) -> View<'a> {
    let queue = model.catalog.page == Page::Queue;
    let player = &model.player;
    let current = if queue {
        player.queue.index == index
    } else {
        player.queue.current().is_some_and(|t| t.id == track.id)
    };
    let external = model.providers.external_only(track);
    let (play, bookmark) = if external {
        (None, bookmark_action(model, track, index))
    } else {
        let new_search = matches!(model.catalog.page, Page::Search(_)) && !model.follows_catalog();
        let play = if current
            && (queue || player.starting() || player.active && (player.playing || !new_search))
        {
            Player::Key(MediaKey::Toggle)
        } else {
            Player::Play(index)
        };
        (Some(Msg::Player(play)), None)
    };
    let lang = model.config.language;
    let actions = row![
        action(glyph::INFO_CIRCLE, lang.track_info(), Msg::Details(index)),
        bookmark,
        icons::button(icons::STAR)
            .variant(ButtonVariant::selected(track.favorite))
            .on_press(Msg::Library(Library::Favorite(index))),
        model.can_download(track).then(|| {
            icons::button(glyph::DOWNLOAD)
                .variant(ButtonVariant::Neutral)
                .on_press(Msg::Transfer(Transfer::Queue(Some(index))))
        }),
        icons::button(icons::PLAYLIST_PLUS).on_press(Msg::Library(Library::ChoosePlaylist(index))),
        (queue || !external).then(|| queue_tools(lang, queue, index)),
    ]
    .spacing(gap::SM);
    let source = provider_badge::compact(lang, model.providers.badge(track));
    TrackRow {
        title: &track.title,
        artist: &track.artist,
        artwork: model.artwork.thumbnail(track),
        current,
        duration_ms: track.duration_ms,
        boundaries: graphemes,
    }
    .view(source, play, actions)
}

fn bookmark_action(model: &Model, track: &Track, index: usize) -> Option<Button<'static, Msg>> {
    let service = model.providers.find(&track.provider)?;
    let button = if let Some(url) = service.collection_link(track) {
        let page = Page::from_link(&model.providers, url.as_str());
        let icon = if page.as_ref().is_some_and(Page::is_album) {
            icons::ALBUM
        } else {
            icons::PLAYLIST_MUSIC
        };
        icons::button(icon).on_press_maybe(page.map(Msg::Navigate))
    } else {
        icons::button(glyph::EXTERNAL_LINK).on_press(Msg::Library(Library::OriginalAt(index)))
    };
    Some(button.variant(ButtonVariant::Neutral))
}

fn queue_tools(lang: Language, queue: bool, index: usize) -> View<'static> {
    if queue {
        return action(
            glyph::MINUS,
            lang.remove_from_queue(),
            Msg::Player(Player::Remove(index)),
        );
    }
    row![
        action(
            icons::PLAYLIST_PLAY,
            lang.play_next(),
            Msg::Player(Player::Next(index))
        ),
        action(
            glyph::PLUS,
            lang.append_queue(),
            Msg::Player(Player::Append(index))
        ),
    ]
    .into()
}
