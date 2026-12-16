use super::{Column, Model, Msg, View, gap};
use crate::app::fullscreen::Action;
use std::ops::Range;
use uikit::Sizable;
use uikit::scrollbar;
use uikit::widgets::ScrollList;
pub(super) use uikit::widgets::scroll_list::virtual_rows;

#[cfg(test)]
#[path = "../../../tests/app/viewport.rs"]
mod tests;

pub(super) const MAX_VISIBLE: usize = 96;

pub(super) enum List {
    Catalog,
    FullscreenQueue,
    MiniQueue,
    Panel,
    Dialog(f32),
}

impl List {
    pub(super) fn view(self, rows: Column<'_, Msg>) -> View<'_> {
        let list = ScrollList::new(rows).outside(scrollbar::SAFE_PADDING);
        match self {
            Self::Catalog => list.id("songs"),
            Self::FullscreenQueue => list.id("fullscreen-queue").compact().outside(gap::SM),
            Self::MiniQueue => list.id(crate::app::mini::LIST).compact().outside(0.0),
            Self::Panel => list,
            Self::Dialog(limit) => list.h(iced::Shrink).max_height(limit),
        }
        .into()
    }
}

pub(super) fn rows<'a>(
    model: &Model,
    range: &Range<usize>,
    total: usize,
    row: f32,
    items: impl IntoIterator<Item = impl Into<View<'a>>>,
) -> Column<'a, Msg> {
    let screen = &model.fullscreen;
    let (current, on_scroll): (_, fn(usize, usize) -> Msg) = if screen.open() {
        ((screen.first, screen.visible), |first, visible| {
            Msg::Screen(Action::Scroll(first, visible))
        })
    } else {
        ((model.catalog.first, model.catalog.visible), Msg::Scroll)
    };
    virtual_rows(range, total, row, current, MAX_VISIBLE, on_scroll, items)
}
