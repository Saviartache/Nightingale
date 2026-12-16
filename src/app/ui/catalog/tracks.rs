use super::*;
use crate::app::RemotePage;
use crate::platform::MediaKey;
use iced::widget::{column, sensor, tooltip};

const LOADING_ROWS: usize = 3;

pub(super) fn list(model: &Model) -> View<'_> {
    let rows = model.rows();
    let range = model.range();
    let mut list = viewport::rows(model, &range, TRACK_ROW);
    for rank in range.clone() {
        let index = model.row_slot(rank);
        list = list.push(track_row(model, index, &rows[index]));
    }
    list = list.push(Space::new().height((model.row_count() - range.end) as f32 * TRACK_ROW));
    finish(model, list)
}

pub(super) fn finish<'a>(model: &'a Model, mut list: Column<'a, Msg>) -> View<'a> {
    let catalog = &model.catalog;
    if catalog.show_loading {
        list = list.push(loading::rows(LOADING_ROWS));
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
    List::Catalog.view(list)
}

fn remote_footer(model: &Model, page: RemotePage) -> View<'static> {
    let ticket = model.catalog.generation;
    match page {
        RemotePage::Next(_) => sensor(loading::rows(LOADING_ROWS))
            .key((ticket, page))
            .anticipate(TRACK_ROW)
            .on_show(move |_| Msg::MoreRemote(ticket, page))
            .into(),
        RemotePage::Retry(_) => {
            let retry = icons::button(glyph::REFRESH).on_press(Msg::MoreRemote(ticket, page));
            let lang = model.config.language;
            let names = model.catalog.search.retry_names(&model.providers, lang);
            let action = tooltip(
                retry,
                text(format!("{} · {names}", lang.retry_search())),
                tooltip::Position::Top,
            )
            .style(uikit::container::card);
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
    let content = Button::new(track_content(model, track, current))
        .height(TRACK_CONTENT_HEIGHT)
        .width(Fill)
        .padding([0.0, gap::SM])
        .on_press_maybe(play)
        .build()
        .style(uikit::button::tab(false));
    let lang = model.config.language;
    let actions = row![
        action(glyph::INFO_CIRCLE, lang.track_info(), Msg::Details(index)),
        bookmark,
        icons::button(icons::STAR)
            .variant(selected(track.favorite))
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
    container(row![content, actions].align_y(Center))
        .height(TRACK_ROW)
        .into()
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

fn action(symbol: char, label: &'static str, message: Msg) -> View<'static> {
    tooltip(tool(symbol, message), label, tooltip::Position::Top)
        .style(uikit::container::card)
        .padding(gap::SM)
        .into()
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

fn track_content<'a>(model: &'a Model, track: &'a Track, current: bool) -> Row<'a, Msg> {
    let tone = if current {
        LabelTone::Accent
    } else {
        LabelTone::Normal
    };
    let badge = model.providers.badge(track);
    let artist = track.artist.trim();
    let artist = (!artist.is_empty()).then(|| label(artist, size::LEAD, LabelTone::Muted));
    let title = column![
        label(&track.title, size::TITLE, tone),
        row![
            provider_badge::compact(model.config.language, badge),
            artist
        ]
        .align_y(Center)
        .spacing(gap::SM),
    ]
    .spacing(gap::XS);
    let duration = if track.duration_ms == 0 {
        "—".into()
    } else {
        time(track.duration_ms)
    };
    row![
        cover(model, Some(track), COVER),
        container(title).clip(true).width(Fill),
        text(duration)
            .font(font::MONO)
            .size(size::LEAD)
            .width(DURATION_WIDTH)
            .align_x(Center),
    ]
    .align_y(Center)
    .spacing(gap::SM)
}
