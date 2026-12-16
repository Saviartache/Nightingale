use super::*;
use crate::app::mini::{ROW, SEARCH};
use iced::widget::column;
use uikit::widgets::DropZone;

pub(super) fn view(model: &Model) -> View<'_> {
    let lang = model.config.language;
    let queue = &model.player.queue;
    let len = model.mini.len(queue);
    let error = match &model.notice {
        Some((true, reason)) => Some(error_row(lang, reason)),
        _ => None,
    };
    let content = if queue.tracks.is_empty() {
        empty(lang, model.importing > 0, error.is_some())
    } else if len == 0 {
        container(muted(lang.nothing_found())).center(Fill).into()
    } else {
        tracks(model, len)
    };
    column![
        divider(),
        toolbar(model),
        divider(),
        content,
        error,
        divider(),
        footer(model)
    ]
    .height(Fill)
    .width(Fill)
    .into()
}

fn error_row(lang: Language, reason: &str) -> View<'_> {
    let message = text(lang.message(reason))
        .size(size::BODY)
        .wrapping(text::Wrapping::WordOrGlyph);
    let message = container(message).padding(iced::padding::right(scrollbar::SAFE_PADDING));
    let detail = scrollable(message)
        .width(Fill)
        .direction(scrollbar::vertical())
        .style(scrollbar::style());
    let content = row![
        icons::mark(glyph::WARNING, icons::COMPACT)
            .width(CONTROL)
            .style(text::danger),
        detail,
        button(glyph::CLOSE, Msg::Dismiss, false),
    ]
    .align_y(Center)
    .spacing(gap::SM)
    .padding([0.0, gap::SM])
    .height(ROW);
    container(content)
        .style(|theme: &iced::Theme| {
            let tint = uikit::color::with_alpha(theme.palette().danger, surface::L3);
            container::Style::default().background(tint)
        })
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
    let lang = model.config.language;
    let action = Msg::MiniAction;
    let search = &model.mini.search;
    let mid: View<'_> = match search {
        Some(query) => TextInput::new(lang.search_queue(), query)
            .id(SEARCH)
            .height(CONTROL)
            .size(size::BODY)
            .on_input(|s| Msg::MiniAction(Action::Query(s)))
            .into(),
        None => {
            let caption = if model.player.queue.tracks.is_empty() {
                lang.empty()
            } else {
                lang.queue()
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

fn empty(lang: Language, busy: bool, compact: bool) -> View<'static> {
    let (symbol, caption) = if busy {
        (glyph::SPINNER, lang.importing())
    } else {
        (glyph::DOWNLOAD, lang.drop_files())
    };
    let content = column![icons::mark(symbol, 44.0), text(caption).size(size::LEAD)];
    let zone = DropZone::new(content.align_x(Center).spacing(gap::SM))
        .fill(true)
        .padding(0)
        .h(Fill);
    let zone = if busy {
        zone
    } else {
        zone.on_press(Msg::Library(Library::Pick))
    };
    let padding = if compact { gap::XS } else { gap::LG };
    container(zone)
        .padding([padding, gap::LG])
        .center(Fill)
        .into()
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
    List::MiniQueue.view(list)
}

fn entry(model: &Model, rank: usize, slot: usize) -> View<'_> {
    let queue = &model.player.queue;
    let track = &queue.tracks[slot];
    let current = slot == queue.index;
    let (marker, play) = if current {
        (
            player::play_icon(model).view(icons::COMPACT, CONTROL),
            Player::Key(MediaKey::Toggle),
        )
    } else {
        (
            text((rank + 1).to_string())
                .size(size::BODY)
                .width(CONTROL)
                .align_x(Center)
                .into(),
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
        artist(model, track, size::MICRO),
    ]
    .width(Fill);
    let clock = (track.duration_ms != 0).then(|| text(time(track.duration_ms)).size(size::BODY));
    let content = row![marker, labels, clock].spacing(gap::SM).align_y(Center);
    let play = Button::new(content)
        .width(Fill)
        .height(ROW)
        .padding(iced::padding::right(gap::SM))
        .on_press(Msg::Player(play))
        .build()
        .style(move |theme, status| {
            let mut style = uikit::button::tab(current)(theme, status);
            style.border.radius = Default::default();
            style
        });
    mouse_area(play)
        .on_right_press(Msg::Player(Player::Remove(slot)))
        .into()
}

fn footer(model: &Model) -> View<'_> {
    let queue = &model.player.queue;
    let loaded = queue.current().is_some();
    let count = if loaded {
        format!("{} / {}", queue.rank() + 1, queue.tracks.len())
    } else {
        model.config.language.empty().into()
    };
    let tool = |icon, msg| button(icon, loaded.then_some(msg), false);
    row![
        add(model),
        tool(glyph::MINUS, Msg::Player(Player::Remove(queue.index))),
        tool(glyph::PENCIL, Msg::MiniAction(Action::Details)),
        button(glyph::FOLDER, Msg::MiniAction(Action::Library), false),
        tool(glyph::TRASH, Msg::Player(Player::Clear)),
        tool(icons::PLAYLIST_PLAY, Msg::MiniAction(Action::Current)),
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
