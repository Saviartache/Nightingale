use super::{Msg, View, container, radius};
use iced::advanced::image::{Handle, Image, Renderer as _};
use iced::advanced::widget::{Tree, tree};
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, renderer};
use iced::time::Duration;
use iced::{Animation, Element, Event, Length, Rectangle, Renderer, Size, Theme, window};
use std::{cell::Cell, rc::Rc};

// Iced updates the top of a stack first. The controls report the actual
// artwork rectangle before the grid prepares the same frame.
#[derive(Default, Clone)]
pub(super) struct Slot(Rc<Cell<Placement>>);

#[derive(Default, Clone, Copy)]
struct Placement {
    centered: Rectangle,
    rect: Rectangle,
    fade: f32,
}

impl Slot {
    pub(super) fn begin_layout(&self, bounds: Rectangle, fade: f32) {
        let side = bounds.width.min(bounds.height) * 0.68;
        let centered = |side| Rectangle {
            x: bounds.center_x() - side * 0.5,
            y: bounds.center_y() - side * 0.5,
            width: side,
            height: side,
        };
        // A compact layout may leave no room for artwork beside the controls.
        self.0.set(Placement {
            centered: centered(side),
            rect: centered(side * fade),
            fade,
        });
    }

    fn place(&self, active: Rectangle) {
        let mut placement = self.0.get();
        let mix = |a: f32, b: f32| a + (b - a) * placement.fade;
        let centered = placement.centered;
        placement.rect = Rectangle {
            x: mix(active.x, centered.x),
            y: mix(active.y, centered.y),
            width: mix(active.width, centered.width),
            height: mix(active.height, centered.height),
        };
        self.0.set(placement);
    }

    pub(super) fn rect(&self) -> Rectangle {
        self.0.get().rect
    }

    pub(super) fn fade(&self) -> f32 {
        self.0.get().fade
    }

    pub(super) fn view(&self, handle: Handle, side: f32) -> View<'static> {
        container(Element::new(Reveal {
            slot: self.clone(),
            handle,
        }))
        .width(side)
        .height(side)
        .into()
    }
}

struct Reveal {
    slot: Slot,
    handle: Handle,
}

struct Fade {
    hover: Animation<bool>,
    opacity: f32,
}

impl Widget<Msg, Theme, Renderer> for Reveal {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Fade>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Fade {
            hover: Animation::new(false).duration(Duration::from_millis(180)),
            opacity: 0.0,
        })
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, Length::Fill, Length::Fill)
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, Msg>,
        _: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<Fade>();
        let hovered = cursor.is_over(layout.bounds());
        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            self.slot.place(layout.bounds());
            state.hover.go_mut(hovered, *now);
            state.opacity = state.hover.interpolate(0.0, 1.0, *now);
            if state.hover.is_animating(*now) {
                shell.request_redraw();
            }
        } else if hovered != state.hover.value() {
            shell.request_redraw();
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _: &Theme,
        _: &renderer::Style,
        _: Layout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
    ) {
        let opacity = tree.state.downcast_ref::<Fade>().opacity;
        if opacity > 0.0 {
            let mut image = Image::new(self.handle.clone()).opacity(opacity).snap(true);
            image.border_radius = radius::SURFACE.into();
            let rect = self.slot.rect();
            renderer.draw_image(image, rect, rect);
        }
    }
}
