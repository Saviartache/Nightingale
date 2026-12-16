use super::*;
use crate::app::mini::{ROW, SEARCH};
use uikit::widget::column;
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
    Notice::danger(lang.message(reason))
        .compact()
        .h(ROW)
        .dismiss(button(glyph::CLOSE, Msg::Dismiss, false))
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
            SplitBadge::new(caption).into()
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
    let entries = range.clone().filter_map(|row| {
        let rank = state.rank(row);
        model
            .player
            .queue
            .slot(rank)
            .map(|slot| entry(model, rank, slot))
    });
    let list = viewport::virtual_rows(
        &range,
        len,
        ROW,
        position,
        viewport::MAX_VISIBLE,
        |first, visible| Msg::MiniAction(Action::Scroll(first, visible)),
        entries,
    );
    ScrollList::new(list)
        .id(crate::app::mini::LIST)
        .compact()
        .outside(0.0)
        .into()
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
        .list_row(current)
        .width(Fill)
        .height(ROW)
        .padding(uikit::padding::right(gap::SM))
        .on_press(Msg::Player(play));
    uikit::widgets::controls::context_action(play, Some(Msg::Player(Player::Remove(slot))))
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
        text(count).size(size::MICRO).style(text::secondary),
    ]
    .spacing(gap::XS)
    .align_y(Center)
    .padding(uikit::Padding {
        left: gap::XS,
        right: gap::XL,
        ..Default::default()
    })
    .into()
}
