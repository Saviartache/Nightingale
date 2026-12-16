use super::{View, container};
use iced::advanced::image::Handle;
use iced::{Color, Rectangle, Size, Vector};
use std::{cell::Cell, rc::Rc};
use uikit::widgets::{HoverImage, hover_image};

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

    pub(super) fn position(&self) -> Position {
        self.0.get().position
    }

    pub(super) fn fade(&self) -> f32 {
        self.0.get().fade
    }

    pub(super) fn view(&self, handle: Handle, side: f32) -> View<'static> {
        container(HoverImage::new(handle).placement(self.clone()))
            .width(side)
            .height(side)
            .into()
    }
}

impl hover_image::Placement for Slot {
    fn measured(&self, size: Size) {
        self.set_side(size.width);
    }

    fn frame(&self, active: Rectangle) {
        let mut placement = self.0.get();
        placement.position.offset = active.center() - placement.bounds.center();
        self.0.set(placement);
    }

    fn draw_bounds(&self, _: Rectangle) -> Rectangle {
        let placement = self.0.get();
        placement.position.rect(placement.bounds, placement.fade)
    }
}
