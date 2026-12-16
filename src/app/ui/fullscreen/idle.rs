use super::{Msg, View, album, grid};
use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, overlay, renderer};
use iced::mouse::{Button, Cursor, Event as Mouse, Interaction};
use iced::time::{Duration, Instant};
use iced::{
    Animation, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector, animation,
    touch, window,
};

const TIMEOUT: Duration = Duration::from_secs(3);
const FADE: Duration = Duration::from_millis(240);

pub(super) fn controls(content: View<'_>, pinned: bool, slot: album::Slot) -> View<'_> {
    let panel = Element::new(Controls {
        content,
        pinned,
        slot,
    });
    iced::widget::stack![panel, grid::transition()].into()
}

struct Controls<'a> {
    content: View<'a>,
    pinned: bool,
    slot: album::Slot,
}

#[derive(Default)]
struct State {
    deadline: Option<Instant>,
    transition: Option<Animation<bool>>,
    fade: f32,
    pointer: Option<Point>,
    pressed: bool,
    touches: usize,
}

impl State {
    fn input(&mut self, event: &Event) -> bool {
        match event {
            Event::Mouse(Mouse::CursorMoved { position }) => {
                return self.pointer.replace(*position) != Some(*position);
            }
            Event::Mouse(Mouse::ButtonPressed(Button::Left)) => self.pressed = true,
            Event::Mouse(Mouse::ButtonReleased(Button::Left)) => self.pressed = false,
            Event::Touch(touch::Event::FingerPressed { .. }) => self.touches += 1,
            Event::Touch(touch::Event::FingerLifted { .. } | touch::Event::FingerLost { .. }) => {
                self.touches = self.touches.saturating_sub(1);
            }
            Event::Window(window::Event::Unfocused) | Event::Mouse(Mouse::CursorLeft) => {
                let dragging = self.pressed || self.touches > 0;
                self.pressed = false;
                self.touches = 0;
                self.pointer = None;
                return dragging;
            }
            Event::Mouse(
                Mouse::CursorEntered | Mouse::WheelScrolled { .. } | Mouse::ButtonPressed(_),
            )
            | Event::Touch(touch::Event::FingerMoved { .. })
            | Event::Keyboard(_) => {}
            _ => return false,
        }
        true
    }

    fn redraw(&mut self, now: Instant, shell: &mut Shell<'_, Msg>) -> bool {
        let transition = self.transition.get_or_insert_with(|| {
            Animation::new(false)
                .duration(FADE)
                .easing(animation::Easing::EaseInOut)
        });
        if !self.pressed && self.touches == 0 {
            let deadline = *self.deadline.get_or_insert(now + TIMEOUT);
            if now < deadline {
                shell.request_redraw_at(deadline);
            }
        }
        // A static grid may wake well after the deadline.
        let expired = self.deadline.filter(|&deadline| now >= deadline);
        transition.go_mut(expired.is_some(), expired.unwrap_or(now));
        self.fade = transition.interpolate(0.0, 1.0, now);
        if transition.is_animating(now) {
            shell.request_redraw_at(now + grid::INTERVAL);
        }
        expired.is_none() || self.fade < 1.0
    }

    fn update(&mut self, event: &Event, shell: &mut Shell<'_, Msg>) -> bool {
        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            return self.redraw(*now, shell);
        }
        if self.input(event) {
            self.deadline = None;
            if self.fade > 0.0 {
                shell.request_redraw();
            } else if !self.pressed && self.touches == 0 {
                shell.request_redraw_at(Instant::now());
            }
        }
        // A wake-up press may reach the grid but never a hidden control.
        self.fade < 1.0
    }
}

impl Widget<Msg, Theme, Renderer> for Controls<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        if self.pinned {
            *tree.state.downcast_mut::<State>() = State::default();
        }
        tree.children[0].diff(&self.content);
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        // Layout still runs on resize while hidden controls receive no redraw events.
        self.slot.set_side(0.0);
        self.content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Msg>,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let forward = self.pinned || state.update(event, shell);
        if matches!(event, Event::Window(window::Event::RedrawRequested(_))) {
            self.slot.begin_frame(layout.bounds(), state.fade);
        }
        if forward {
            self.content.as_widget_mut().update(
                &mut tree.children[0],
                event,
                layout,
                cursor,
                renderer,
                clipboard,
                shell,
                viewport,
            );
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> Interaction {
        if tree.state.downcast_ref::<State>().fade >= 1.0 {
            return Interaction::None;
        }
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: Cursor,
        viewport: &Rectangle,
    ) {
        if tree.state.downcast_ref::<State>().fade < 1.0 {
            let changing = self.slot.tint().map(super::artwork_theme);
            self.content.as_widget().draw(
                &tree.children[0],
                renderer,
                changing.as_ref().unwrap_or(theme),
                style,
                layout,
                cursor,
                viewport,
            );
        }
    }

    fn overlay<'a>(
        &'a mut self,
        tree: &'a mut Tree,
        layout: Layout<'a>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'a, Msg, Theme, Renderer>> {
        if tree.state.downcast_ref::<State>().fade >= 1.0 {
            return None;
        }
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}
