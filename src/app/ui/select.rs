use super::{Msg, View, gap};
use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Layout, Overlay, Shell, Widget, layout, mouse, overlay, renderer};
use iced::{Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector};
use uikit::widgets::Select;

#[cfg(all(test, feature = "desktop-test"))]
#[path = "../../../tests/app/select.rs"]
mod tests;

const MAX_HEIGHT: f32 = 180.0;

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Choice<T>(pub &'static str, pub T);

impl<T> std::fmt::Display for Choice<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

pub(super) fn select<'a, T: ToString + PartialEq + Clone + 'a>(
    options: impl IntoIterator<Item = T>,
    selected: Option<T>,
    height: f32,
    on_select: impl Fn(T) -> Msg + 'a,
) -> View<'a> {
    bounded(Select::new(options, selected, on_select).height(height))
}

pub(super) fn bounded<'a, T: ToString + PartialEq + Clone + 'a>(
    select: Select<'a, T, Msg>,
) -> View<'a> {
    Element::new(Field(select.view()))
}

struct Field<'a>(View<'a>);

impl Widget<Msg, Theme, Renderer> for Field<'_> {
    fn tag(&self) -> tree::Tag {
        self.0.as_widget().tag()
    }

    fn state(&self) -> tree::State {
        self.0.as_widget().state()
    }

    fn size(&self) -> Size<Length> {
        self.0.as_widget().size()
    }

    fn children(&self) -> Vec<Tree> {
        self.0.as_widget().children()
    }

    fn diff(&self, tree: &mut Tree) {
        self.0.as_widget().diff(tree);
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.0.as_widget_mut().layout(tree, renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.0
            .as_widget_mut()
            .operate(tree, layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Msg>,
        viewport: &Rectangle,
    ) {
        self.0.as_widget_mut().update(
            tree, event, layout, cursor, renderer, clipboard, shell, viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.0
            .as_widget()
            .mouse_interaction(tree, layout, cursor, viewport, renderer)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.0
            .as_widget()
            .draw(tree, renderer, theme, style, layout, cursor, viewport);
    }

    fn overlay<'a>(
        &'a mut self,
        tree: &'a mut Tree,
        layout: Layout<'a>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'a, Msg, Theme, Renderer>> {
        // Measure the native scrollable below a field at y=0, then place it in window coordinates.
        let menu = self.0.as_widget_mut().overlay(
            tree,
            layout,
            renderer,
            viewport,
            Vector::new(translation.x, -layout.position().y),
        )?;
        Some(overlay::Element::new(Box::new(Menu {
            menu,
            field: layout.bounds() + translation,
        })))
    }
}

struct Menu<'a> {
    menu: overlay::Element<'a, Msg, Theme, Renderer>,
    field: Rectangle,
}

impl Overlay<Msg, Theme, Renderer> for Menu<'_> {
    fn layout(&mut self, renderer: &Renderer, bounds: Size) -> layout::Node {
        let above = self.field.y - gap::XS;
        let bottom = self.field.y + self.field.height + gap::XS;
        let below = bounds.height - bottom;
        let height = above.max(below).clamp(0.0, MAX_HEIGHT);
        let limits = Size::new(bounds.width, self.field.height + height);
        let node = self.menu.as_overlay_mut().layout(renderer, limits);
        let y = if below > above {
            bottom
        } else {
            above - node.size().height
        };
        node.move_to((self.field.x, y))
    }

    fn update(
        &mut self,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Msg>,
    ) {
        self.menu
            .as_overlay_mut()
            .update(event, layout, cursor, renderer, clipboard, shell);
    }

    fn mouse_interaction(
        &self,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.menu
            .as_overlay()
            .mouse_interaction(layout, cursor, renderer)
    }

    fn draw(
        &self,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
    ) {
        self.menu
            .as_overlay()
            .draw(renderer, theme, style, layout, cursor);
    }
}
