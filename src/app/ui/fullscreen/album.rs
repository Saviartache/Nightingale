use super::{Msg, View, container, radius};
use iced::advanced::image::{Handle, Image, Renderer as _};
use iced::advanced::widget::{Tree, tree};
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, renderer};
use iced::time::{Duration, Instant};
use iced::{Animation, Element, Event, Length, Rectangle, Renderer, Size, Theme, window};
use std::{cell::Cell, rc::Rc};

// Iced updates the top of a stack first. The controls report the actual
// artwork rectangle before the grid prepares the same frame.
#[derive(Default, Clone)]
pub(super) struct Slot(Rc<Cell<Option<Rectangle>>>);

impl Slot {
    pub(super) fn begin_layout(&self) {
        // A compact layout may leave no room for a cover next to the controls.
        self.0.set(Some(Rectangle::default()));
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

#[derive(Default)]
pub(super) struct Placement {
    pub(super) rect: Rectangle,
    centering: Option<(Instant, Rectangle)>,
}

impl Placement {
    pub(super) fn update(&mut self, slot: &Slot, bounds: Rectangle, now: Instant) -> bool {
        if let Some(rect) = slot.0.take() {
            self.centering = None;
            self.rect = Rectangle {
                x: rect.x - bounds.x,
                y: rect.y - bounds.y,
                ..rect
            };
            return false;
        }
        let (start, from) = *self.centering.get_or_insert((now, self.rect));
        let progress = (now.duration_since(start).as_secs_f32() / 0.24).min(1.0);
        let ease = progress * progress * (3.0 - 2.0 * progress);
        let mix = |a: f32, b: f32| a + (b - a) * ease;
        let side = bounds.width.min(bounds.height) * 0.68;
        self.rect = Rectangle {
            x: mix(from.x, (bounds.width - side) * 0.5),
            y: mix(from.y, (bounds.height - side) * 0.5),
            width: mix(from.width, side),
            height: mix(from.height, side),
        };
        progress < 1.0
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
            self.slot.0.set(Some(layout.bounds()));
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
        layout: Layout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
    ) {
        let opacity = tree.state.downcast_ref::<Fade>().opacity;
        if opacity > 0.0 {
            let mut image = Image::new(self.handle.clone()).opacity(opacity).snap(true);
            image.border_radius = radius::SURFACE.into();
            renderer.draw_image(image, layout.bounds(), layout.bounds());
        }
    }
}
