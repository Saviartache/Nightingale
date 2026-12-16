use super::{Msg, View, container, radius};
use iced::advanced::image::{Handle, Image, Renderer as _};
use iced::advanced::widget::{Tree, tree};
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, renderer};
use iced::time::Duration;
use iced::{
    Animation, Color, Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector, window,
};
use std::{cell::Cell, rc::Rc};

// Iced updates the top of a stack first. The controls report the actual
// artwork rectangle before the grid prepares the same frame.
#[derive(Default, Clone)]
pub(super) struct Slot(Rc<Cell<Placement>>);

#[derive(Default, Clone, Copy)]
struct Placement {
    side: f32,
    bounds: Rectangle,
    position: Position,
    fade: f32,
    tint: Option<Color>,
}

#[derive(Default, Clone, Copy)]
pub(super) struct Position {
    side: f32,
    offset: Vector,
}

impl Position {
    pub(super) fn rect(self, bounds: Rectangle, fade: f32) -> Rectangle {
        let side = self.side.min(bounds.width).min(bounds.height);
        let center = bounds.center() + self.offset * (1.0 - fade);
        Rectangle {
            x: (center.x - side * 0.5).clamp(bounds.x, bounds.x + (bounds.width - side)),
            y: (center.y - side * 0.5).clamp(bounds.y, bounds.y + (bounds.height - side)),
            width: side,
            height: side,
        }
    }
}

impl Slot {
    pub(super) fn set_tint(&self, tint: Option<Color>) {
        self.0.set(Placement {
            tint,
            ..self.0.get()
        });
    }

    pub(super) fn tint(&self) -> Option<Color> {
        self.0.get().tint
    }

    pub(super) fn set_side(&self, side: f32) {
        self.0.set(Placement {
            side,
            ..self.0.get()
        });
    }

    pub(super) fn begin_frame(&self, bounds: Rectangle, fade: f32) {
        let mut placement = self.0.get();
        let side = if placement.side > 0.0 {
            placement.side
        } else {
            // A compact layout may leave no room for artwork beside the controls.
            bounds.width.min(bounds.height) * 0.68 * fade
        };
        placement.bounds = bounds;
        placement.position = Position {
            side,
            offset: Vector::ZERO,
        };
        placement.fade = fade;
        self.0.set(placement);
    }

    fn place(&self, active: Rectangle) {
        let mut placement = self.0.get();
        placement.position.offset = active.center() - placement.bounds.center();
        self.0.set(placement);
    }

    pub(super) fn position(&self) -> Position {
        self.0.get().position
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
        let node = layout::atomic(limits, Length::Fill, Length::Fill);
        self.slot.set_side(node.size().width);
        node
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
            let placement = self.slot.0.get();
            let rect = placement.position.rect(placement.bounds, placement.fade);
            renderer.draw_image(image, rect, rect);
        }
    }
}
