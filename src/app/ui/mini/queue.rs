use super::*;
use crate::app::mini::{ROW, SEARCH};
use iced::widget::column;
use uikit::widgets::DropZone;

pub(super) fn view(model: &Model) -> View<'_> {
    let queue = &model.player.queue;
    let len = model.mini.len(queue);
    let content = if queue.tracks.is_empty() {
        empty(model.importing > 0)
    } else if len == 0 {
        container(muted("Ничего не найдено")).center(Fill).into()
    } else {
        tracks(model, len)
    };
    column![
        divider(),
        toolbar(model),
        divider(),
        content,
        divider(),
        footer(model)
    ]
    .height(Fill)
    .width(Fill)
    .into()
}

fn add(model: &Model) -> View<'static> {
    if model.importing == 0 {
        button(glyph::PLUS, Msg::Library(Library::Pick), false)
    } else {
        button(glyph::SPINNER, None, false)
    }
}

fn toolbar(model: &Model) -> View<'_> {
    let action = Msg::MiniAction;
    let search = &model.mini.search;
    let mid: View<'_> = match search {
        Some(query) => TextInput::new("Поиск в очереди", query)
            .id(SEARCH)
            .height(CONTROL)
            .size(size::BODY)
            .on_input(|s| Msg::MiniAction(Action::Query(s)))
            .into(),
        None => {
            let caption = if model.player.queue.tracks.is_empty() {
                "Пусто"
            } else {
                "Очередь"
            };
            container(text(caption).size(size::BODY))
                .padding([2.0, gap::SM])
                .style(|theme: &iced::Theme| {
                    container::Style::default()
                        .background(hairline::soft(&theme.palette()))
                        .border(iced::border::rounded(radius::CONTROL))
                })
                .into()
        }
    };
    row![
        button(glyph::FOLDER_OPEN, action(Action::Library), false),
        button(
            if search.is_some() {
                glyph::CLOSE
            } else {
                glyph::SEARCH
            },
            action(Action::Search),
            search.is_some()
        ),
        container(mid).width(Fill),
        add(model),
    ]
    .spacing(gap::XS)
    .padding([0.0, gap::SM])
    .align_y(Center)
    .into()
}

fn empty(busy: bool) -> View<'static> {
    let content = if busy {
        column![
            icon(glyph::SPINNER).size(40).line_height(1.0),
            text("Импортируем музыку…").size(size::LEAD)
        ]
    } else {
        column![
            icon(glyph::DOWNLOAD).size(44).line_height(1.0),
            text("Перетащите файлы сюда").size(size::LEAD)
        ]
    };
    let zone = DropZone::new(content.align_x(Center).spacing(gap::SM))
        .fill(true)
        .padding(0)
        .h(Fill);
    let zone = if busy {
        zone
    } else {
        zone.on_press(Msg::Library(Library::Pick))
    };
    container(zone).padding(gap::LG).center(Fill).into()
}

fn tracks(model: &Model, len: usize) -> View<'_> {
    let state = &model.mini;
    let range = state.range(len);
    let position = (state.first, state.visible);
    let mut list = viewport::virtual_rows(&range, ROW, position, |first, visible| {
        Msg::MiniAction(Action::Scroll(first, visible))
    });
    for row in range.clone() {
        let rank = state.rank(row);
        if let Some(slot) = model.player.queue.slot(rank) {
            list = list.push(entry(model, rank, slot));
        }
    }
    list = list.push(Space::new().height((len - range.end) as f32 * ROW));
    container(List::MiniQueue.view(list))
        .padding([0.0, gap::SM])
        .height(Fill)
        .into()
}

fn entry(model: &Model, rank: usize, slot: usize) -> View<'_> {
    let queue = &model.player.queue;
    let track = &queue.tracks[slot];
    let current = slot == queue.index;
    let (marker, play) = if current {
        (
            icon(player::play_icon(model)).size(22).line_height(1.0),
            Player::Key(MediaKey::Toggle),
        )
    } else {
        (
            text((rank + 1).to_string()).size(size::BODY),
            Player::SelectQueued(slot),
        )
    };
    let tone = if current {
        LabelTone::Accent
    } else {
        LabelTone::Normal
    };
    let labels = column![
        label(&track.title, size::BODY, tone),
        label(artist(model, track), size::MICRO, LabelTone::Muted),
    ]
    .width(Fill);
    let clock = (track.duration_ms != 0).then(|| text(time(track.duration_ms)).size(size::BODY));
    let content = row![marker.width(CONTROL).align_x(Center), labels, clock]
        .spacing(gap::SM)
        .align_y(Center);
    let play = Button::new(content)
        .width(Fill)
        .height(ROW - gap::XS)
        .padding(iced::padding::right(gap::SM))
        .on_press(Msg::Player(play))
        .build()
        .style(uikit::button::tab(current));
    row![
        play,
        button(glyph::CLOSE, Msg::Player(Player::Remove(slot)), false)
    ]
    .spacing(gap::XS)
    .align_y(Center)
    .height(ROW)
    .into()
}

fn footer(model: &Model) -> View<'_> {
    let queue = &model.player.queue;
    let loaded = queue.current().is_some();
    let count = if loaded {
        format!("{} / {}", queue.rank() + 1, queue.tracks.len())
    } else {
        "Пусто".into()
    };
    let tool = |icon, msg| button(icon, loaded.then_some(msg), false);
    row![
        add(model),
        tool(glyph::MINUS, Msg::Player(Player::Remove(queue.index))),
        tool(glyph::PENCIL, Msg::MiniAction(Action::Details)),
        button(glyph::FOLDER, Msg::MiniAction(Action::Library), false),
        tool(glyph::TRASH, Msg::Player(Player::Clear)),
        tool(glyph::LIST_UL, Msg::MiniAction(Action::Current)),
        Space::new().width(Fill),
        text(count)
            .size(size::MICRO)
            .style(iced::widget::text::secondary),
    ]
    .spacing(gap::XS)
    .align_y(Center)
    .padding(iced::Padding {
        left: gap::XS,
        right: gap::XL,
        ..Default::default()
    })
    .into()
}
