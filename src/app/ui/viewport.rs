use super::{Column, Model, Msg, View};
use crate::app::fullscreen::Action;
use std::ops::Range;
pub(super) use uikit::widgets::scroll_list::virtual_rows;

#[cfg(test)]
#[path = "../../../tests/app/viewport.rs"]
mod tests;

pub(super) const MAX_VISIBLE: usize = 96;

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
