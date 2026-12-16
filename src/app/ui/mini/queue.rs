use super::*;
use crate::app::mini::{ROW, SEARCH};
use uikit::widgets::media::queue::{Compact, Current, Style, import_area};

pub(super) fn view(model: &Model) -> View<'_> {
    let lang = model.config.language;
    let queue = &model.player.queue;
    let len = model.mini.len(queue);
    let error = match &model.notice {
        Some((true, reason)) => {
            let dismiss = button(glyph::CLOSE, Msg::Dismiss, false);
            Some(Notice::danger(lang.message(reason)).dismiss(dismiss))
        }
        _ => None,
    };
    let content = if queue.tracks.is_empty() {
        empty(lang, model.importing > 0, error.is_some())
    } else if len == 0 {
        container(muted(lang.nothing_found())).center(Fill).into()
    } else {
        tracks(model, len)
    };
    let search = model.mini.search.as_deref().map(|query| {
        TextInput::new(lang.search_queue(), query)
            .id(SEARCH)
            .on_input(|s| Msg::MiniAction(Action::Query(s)))
    });
    Compact {
        current: queue.current().map(|_| Current {
            rank: queue.rank(),
            remove: Msg::Player(Player::Remove(queue.index)),
            edit: Msg::MiniAction(Action::Details),
            clear: Msg::Player(Player::Clear),
            reveal: Msg::MiniAction(Action::Current),
        }),
        count: queue.tracks.len(),
        title: lang.queue(),
        empty: lang.empty(),
        library: Msg::MiniAction(Action::Library),
        add: (model.importing == 0).then_some(Msg::Library(Library::Pick)),
        toggle_search: Msg::MiniAction(Action::Search),
    }
    .view(search, content, error)
}

fn empty(lang: Language, busy: bool, compact: bool) -> View<'static> {
    let caption = if busy {
        lang.importing()
    } else {
        lang.drop_files()
    };
    import_area(
        caption,
        (!busy).then_some(Msg::Library(Library::Pick)),
        compact,
    )
}

fn tracks(model: &Model, len: usize) -> View<'_> {
    let state = &model.mini;
    let range = state.range(len);
    let position = (state.first, state.visible);
    let entries = range.clone().filter_map(|row| {
        let rank = state.rank(row);
        let slot = model.player.queue.slot(rank)?;
        let style = Style::Compact {
            remove: Msg::Player(Player::Remove(slot)),
        };
        Some(player::queued(model, rank, slot, style))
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
