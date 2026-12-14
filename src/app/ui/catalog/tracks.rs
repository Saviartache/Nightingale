use super::*;
use crate::platform::MediaKey;
use iced::widget::{column, tooltip};

pub(super) fn list(model: &Model) -> View<'_> {
    let rows = model.rows();
    let range = model.range();
    let spacer = |n: usize| Space::new().height(n as f32 * TRACK_ROW);
    let mut list = Column::with_capacity(range.len() + 3).push(spacer(range.start));
    for rank in range.clone() {
        let index = model.row_slot(rank);
        list = list.push(track_row(model, index, &rows[index]));
    }
    list = list.push(spacer(rows.len() - range.end));
    let catalog = &model.catalog;
    if catalog.request.is_some() {
        list = list.push(muted("Загружаем музыку…"));
    } else if catalog.more || catalog.remote_offset.is_some() {
        let local = catalog
            .more
            .then(|| Button::neutral("Показать ещё").hug().on_press(Msg::More));
        let online = catalog.remote_offset.map(|_| {
            Button::secondary("Ещё из сервисов")
                .hug()
                .on_press(Msg::MoreRemote)
        });
        list = list.push(row![local, online].spacing(gap::MD));
    }
    scrollable(list.padding(scrollbar::safe(0)))
        .style(scrollbar::style())
        .id("songs")
        .height(Fill)
        .on_scroll(list_scroll(TRACK_ROW))
        .into()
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
        cover(model, Some(track), 40.0),
        title(model, track, index, current),
        text(duration)
            .font(font::MONO)
            .size(size::LEAD)
            .width(48)
            .align_x(Center),
        Button::icon(icons::STAR)
            .variant(selected(track.favorite))
            .on_press(Msg::Library(Library::Favorite(index))),
        model.can_download(track).then(|| {
            Button::neutral("Скачать")
                .hug()
                .on_press(Msg::Transfer(Transfer::Queue(Some(index))))
        }),
        Button::secondary("Добавить")
            .hug()
            .on_press(Msg::Library(Library::ChoosePlaylist(index))),
        queue_tools(queue, index),
    ];
    container(line.align_y(Center).spacing(gap::SM))
        .center_y(TRACK_ROW)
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
        .height(50)
        .padding([0.0, gap::XS])
        .width(Fill)
        .on_press(Msg::Details(index))
        .build()
        .style(uikit::button::tab(false))
        .into()
}
