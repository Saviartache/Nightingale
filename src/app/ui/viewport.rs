use super::{Column, Model, Msg, View, gap, scrollbar};
use crate::app::fullscreen::Action;
use iced::advanced::widget::Tree;
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, renderer};
use iced::widget::{container, scrollable};
use iced::{Element, Event, Fill, Length, Rectangle, Renderer, Size, Theme, padding, window};
use std::ops::Range;

#[cfg(test)]
#[path = "../../../tests/app/viewport.rs"]
mod tests;

pub(super) enum List {
    Catalog,
    FullscreenQueue,
    MiniQueue,
    Panel,
    Dialog(f32),
}

impl List {
    pub(super) fn view(self, rows: Column<'_, Msg>) -> View<'_> {
        let gutter = match self {
            Self::MiniQueue => 0.0,
            Self::FullscreenQueue => gap::SM,
            _ => scrollbar::SAFE_PADDING,
        };
        let direction = match self {
            Self::FullscreenQueue | Self::MiniQueue => {
                let rail = scrollbar::properties()
                    .width(gap::XS)
                    .scroller_width(gap::XS);
                scrollable::Direction::Vertical(rail)
            }
            _ => scrollbar::vertical(),
        };
        let scroll = scrollable(rows.padding(padding::right(gutter)))
            .width(Fill)
            .direction(direction)
            .style(scrollbar::style());
        let scroll = match self {
            Self::Catalog => scroll.id("songs").height(Fill),
            Self::FullscreenQueue => scroll.id("fullscreen-queue").height(Fill),
            Self::MiniQueue => scroll.id(crate::app::mini::LIST).height(Fill),
            Self::Panel => scroll.height(Fill),
            Self::Dialog(_) => scroll,
        };
        // Extend only the scrollbar into the existing margin. Rows keep the header's width.
        let list = container(scroll).padding(padding::right(-gutter));
        match self {
            Self::Dialog(limit) => list.max_height(limit).into(),
            _ => list.into(),
        }
    }
}

pub(super) fn rows<'a>(model: &Model, range: &Range<usize>, row: f32) -> Column<'a, Msg> {
    let screen = &model.fullscreen;
    let current = if screen.open() {
        (screen.first, screen.visible)
    } else {
        (model.catalog.first, model.catalog.visible)
    };
    virtual_rows(
        range,
        row,
        current,
        if screen.open() {
            |first, visible| Msg::Screen(Action::Scroll(first, visible))
        } else {
            Msg::Scroll
        },
    )
}

pub(super) fn virtual_rows<'a>(
    range: &Range<usize>,
    row: f32,
    current: (usize, usize),
    on_scroll: fn(usize, usize) -> Msg,
) -> Column<'a, Msg> {
    let start = ListStart {
        height: range.start as f32 * row,
        row,
        current,
        on_scroll,
    };
    Column::with_capacity(range.len() + 3).push(Element::new(start))
}

// The leading spacer shares the list's origin. Its viewport includes the scroll
// translation even when a resize makes all rows fit and on_scroll stops firing.
struct ListStart {
    height: f32,
    row: f32,
    current: (usize, usize),
    on_scroll: fn(usize, usize) -> Msg,
}

impl ListStart {
    fn changed(&self, top: f32, viewport: &Rectangle) -> Option<Msg> {
        let first = ((viewport.y - top) / self.row) as usize;
        let visible = ((viewport.height / self.row).ceil() as usize + 1).min(96);
        if self.current == (first, visible) {
            return None;
        }
        Some((self.on_scroll)(first, visible))
    }
}

impl Widget<Msg, Theme, Renderer> for ListStart {
    fn size(&self) -> Size<Length> {
        // Column drops Fixed(0) children, but the first row still needs a viewport.
        Size::new(Length::Shrink, Length::Shrink)
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        let intrinsic = Size::new(0.0, self.height);
        layout::Node::new(limits.resolve(Length::Shrink, Length::Shrink, intrinsic))
    }

    fn update(
        &mut self,
        _: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        _: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, Msg>,
        viewport: &Rectangle,
    ) {
        if matches!(event, Event::Window(window::Event::RedrawRequested(_)))
            && let Some(message) = self.changed(layout.bounds().y, viewport)
        {
            shell.publish(message);
        }
    }

    fn draw(
        &self,
        _: &Tree,
        _: &mut Renderer,
        _: &Theme,
        _: &renderer::Style,
        _: Layout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
    ) {
    }
}
