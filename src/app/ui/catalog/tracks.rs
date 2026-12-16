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
    let toggle = current && (queue || player.active || player.starting());
    let external = model.providers.external_only(track);
    let action = if external {
        bookmark_action(model, track, index)
    } else {
        let play = if toggle {
            Player::Key(MediaKey::Toggle)
        } else {
            Player::Play(index)
        };
        let symbol = if toggle {
            player::play_icon(model)
        } else {
            icons::PLAY.into()
        };
        icons::button(symbol)
            .variant(selected(current))
            .on_press(Msg::Player(play))
    };
    let duration = if track.duration_ms == 0 {
        "—".into()
    } else {
        time(track.duration_ms)
    };
    let line = row![
        action,
        cover(model, Some(track), COVER),
        title(model, track, index, current),
        text(duration)
            .font(font::MONO)
            .size(size::LEAD)
            .width(DURATION_WIDTH)
            .align_x(Center),
        icons::button(icons::STAR)
            .variant(selected(track.favorite))
            .on_press(Msg::Library(Library::Favorite(index))),
        model.can_download(track).then(|| {
            icons::button(glyph::DOWNLOAD)
                .variant(ButtonVariant::Neutral)
                .on_press(Msg::Transfer(Transfer::Queue(Some(index))))
        }),
        icons::button(icons::PLAYLIST_PLUS).on_press(Msg::Library(Library::ChoosePlaylist(index))),
        (queue || !external).then(|| queue_tools(model.config.language, queue, index)),
    ];
    container(line.align_y(Center).spacing(gap::SM))
        .height(TRACK_ROW)
        .into()
}

fn bookmark_action(model: &Model, track: &Track, index: usize) -> Button<'static, Msg> {
    let Some(service) = model.providers.find(&track.provider) else {
        return icons::button(icons::MUSIC_NOTE)
            .variant(ButtonVariant::Neutral)
            .on_press(Msg::Details(index));
    };
    if let Some(url) = service.collection_link(track) {
        let page = Page::from_link(&model.providers, url.as_str());
        let icon = if page.as_ref().is_some_and(Page::is_album) {
            icons::ALBUM
        } else {
            icons::PLAYLIST_MUSIC
        };
        return icons::button(icon)
            .variant(ButtonVariant::Neutral)
            .on_press_maybe(page.map(Msg::Navigate));
    }
    icons::button(glyph::EXTERNAL_LINK)
        .variant(ButtonVariant::Neutral)
        .on_press(Msg::Library(Library::OriginalAt(index)))
}

fn queue_tools(lang: Language, queue: bool, index: usize) -> View<'static> {
    let action = |symbol, label: &'static str, action| {
        tooltip(
            tool(symbol, Msg::Player(action)),
            label,
            tooltip::Position::Top,
        )
        .style(uikit::container::card)
        .padding(gap::SM)
    };
    if queue {
        return action(
            glyph::MINUS,
            lang.remove_from_queue(),
            Player::Remove(index),
        )
        .into();
    }
    row![
        action(icons::PLAYLIST_PLAY, lang.play_next(), Player::Next(index)),
        action(glyph::PLUS, lang.append_queue(), Player::Append(index)),
    ]
    .into()
}

fn title<'a>(model: &'a Model, track: &'a Track, index: usize, current: bool) -> View<'a> {
    let tone = if current {
        LabelTone::Accent
    } else {
        LabelTone::Normal
    };
    let badge = model.providers.badge(track);
    let artist = track.artist.trim();
    let artist = (!artist.is_empty()).then(|| artist_link(artist, size::LEAD, LabelTone::Muted));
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
    Button::new(container(title).clip(true).width(Fill))
        .height(TRACK_CONTENT_HEIGHT)
        .padding([0.0, gap::XS])
        .width(Fill)
        .on_press(Msg::Details(index))
        .build()
        .style(uikit::button::tab(false))
        .into()
}
