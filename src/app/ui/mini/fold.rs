use super::{Msg, View};
use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Layout, Renderer as _, Shell, Widget, layout, mouse, renderer};
use iced::widget::Space;
use iced::{Element, Event, Fill, Length, Point, Rectangle, Renderer, Size, Theme, window};

pub(super) fn panel<'a>(
    folding: bool,
    visible: f32,
    full: f32,
    reserve_below: f32,
    content: impl FnOnce() -> View<'a>,
) -> View<'a> {
    if !folding {
        return if visible > 0.0 {
            content()
        } else {
            Space::new().height(0).into()
        };
    }
    Element::new(Folding {
        content: content(),
        full,
        visible,
        reserve_below,
    })
}

// Keep the full layout and tree, but clip from the top and suspend input while folding.
struct Folding<'a> {
    content: View<'a>,
    full: f32,
    visible: f32,
    reserve_below: f32,
}

impl Widget<Msg, Theme, Renderer> for Folding<'_> {
    fn tag(&self) -> tree::Tag {
        self.content.as_widget().tag()
    }

    fn state(&self) -> tree::State {
        self.content.as_widget().state()
    }

    fn children(&self) -> Vec<Tree> {
        self.content.as_widget().children()
    }

    fn diff(&self, tree: &mut Tree) {
        self.content.as_widget().diff(tree);
    }

    fn size(&self) -> Size<Length> {
        Size::new(Fill, Length::Fixed(self.visible))
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        // A redraw can arrive before the OS gives the equalizer more room.
        // Keep the queue at its existing height until the window catches up.
        let limits = limits.shrink(Size::new(0.0, self.reserve_below));
        let size = limits.resolve(Fill, self.size().height, Size::ZERO);
        let full = Size::new(size.width, self.full);
        let child = self
            .content
            .as_widget_mut()
            .layout(tree, renderer, &layout::Limits::new(full, full))
            .move_to(Point::new(0.0, size.height - self.full));
        layout::Node::with_children(size, vec![child])
    }

    // The queue scrolls to the current track on the first frame, even at zero height.
    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content.as_widget_mut().operate(
            tree,
            layout.children().next().unwrap(),
            renderer,
            operation,
        );
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        _: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Msg>,
        viewport: &Rectangle,
    ) {
        // Buttons resolve their active style during the redraw event.
        if matches!(event, Event::Window(window::Event::RedrawRequested(_))) {
            self.content.as_widget_mut().update(
                tree,
                event,
                layout.children().next().unwrap(),
                mouse::Cursor::Unavailable,
                renderer,
                clipboard,
                shell,
                viewport,
            );
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        _: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        if let Some(clip) = layout.bounds().intersection(viewport) {
            renderer.with_layer(clip, |renderer| {
                self.content.as_widget().draw(
                    tree,
                    renderer,
                    theme,
                    style,
                    layout.children().next().unwrap(),
                    mouse::Cursor::Unavailable,
                    &clip,
                );
            });
        }
    }
}
