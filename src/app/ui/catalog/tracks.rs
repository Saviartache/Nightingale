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
    list = list.push(Space::new().height((rows.len() - range.end) as f32 * TRACK_ROW));
    let catalog = &model.catalog;
    if catalog.show_loading {
        list = list.push(loading::rows(LOADING_ROWS));
    } else if catalog.request.is_none() {
        if let Some(page) = catalog.remote_page {
            list = list.push(remote_footer(catalog.generation, page));
        } else if catalog.more {
            let more = Button::icon(glyph::CHEVRON_DOWN)
                .variant(ButtonVariant::Neutral)
                .on_press(Msg::More);
            list = list.push(container(more).center_x(Fill));
        }
    }
    scrollable(list.padding(scrollbar::safe(0)))
        .style(scrollbar::style())
        .id("songs")
        .height(Fill)
        .into()
}

fn remote_footer(ticket: u64, page: RemotePage) -> View<'static> {
    match page {
        RemotePage::Next(_) => sensor(loading::rows(LOADING_ROWS))
            .key((ticket, page))
            .anticipate(TRACK_ROW)
            .on_show(move |_| Msg::MoreRemote(ticket, page))
            .into(),
        RemotePage::Retry(_) => {
            let retry = Button::icon(glyph::REFRESH).on_press(Msg::MoreRemote(ticket, page));
            container(retry).center_x(Fill).into()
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
    let play = if toggle {
        Player::Key(MediaKey::Toggle)
    } else {
        Player::Play(index)
    };
    let symbol = if toggle && (player.playing || player.starting()) {
        icons::PAUSE
    } else {
        icons::PLAY
    };
    let duration = if track.duration_ms == 0 {
        "—".into()
    } else {
        time(track.duration_ms)
    };
    let line = row![
        Button::icon(symbol)
            .variant(selected(current))
            .on_press(Msg::Player(play)),
        cover(model, Some(track), COVER),
        title(model, track, index, current),
        text(duration)
            .font(font::MONO)
            .size(size::LEAD)
            .width(DURATION_WIDTH)
            .align_x(Center),
        Button::icon(icons::STAR)
            .variant(selected(track.favorite))
            .on_press(Msg::Library(Library::Favorite(index))),
        model.can_download(track).then(|| {
            Button::icon(glyph::DOWNLOAD)
                .variant(ButtonVariant::Neutral)
                .on_press(Msg::Transfer(Transfer::Queue(Some(index))))
        }),
        Button::icon(icons::PLAYLIST_PLUS).on_press(Msg::Library(Library::ChoosePlaylist(index))),
        queue_tools(queue, index),
    ];
    container(line.align_y(Center).spacing(gap::SM))
        .height(TRACK_ROW)
        .into()
}

fn queue_tools(queue: bool, index: usize) -> View<'static> {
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
        return action(glyph::MINUS, "Убрать из очереди", Player::Remove(index)).into();
    }
    row![
        action(
            icons::PLAYLIST_PLAY,
            "Слушать следующим",
            Player::Next(index)
        ),
        action(glyph::PLUS, "В конец очереди", Player::Append(index)),
    ]
    .into()
}

fn title<'a>(model: &Model, track: &'a Track, index: usize, current: bool) -> View<'a> {
    let tone = if current {
        LabelTone::Accent
    } else {
        LabelTone::Normal
    };
    let source = model
        .providers
        .find(&track.provider)
        .and_then(|provider| provider.badge())
        .unwrap_or_else(|| {
            if track.provider == "direct" {
                "HTTPS"
            } else {
                &track.format
            }
        });
    let title = column![
        label(&track.title, size::TITLE, tone),
        row![
            Badge::new(source),
            label(artist(model, track), size::LEAD, LabelTone::Muted),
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
