use super::{Msg, View, album};
use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, overlay, renderer};
use iced::mouse::{Button, Cursor, Event as Mouse, Interaction};
use iced::time::{Duration, Instant};
use iced::{
    Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector, touch, window,
};

const TIMEOUT: Duration = Duration::from_secs(3);

pub(super) fn controls(content: View<'_>, pinned: bool, slot: album::Slot) -> View<'_> {
    Element::new(Controls {
        content,
        pinned,
        slot,
    })
}

struct Controls<'a> {
    content: View<'a>,
    pinned: bool,
    slot: album::Slot,
}

#[derive(Default)]
struct State {
    deadline: Option<Instant>,
    hidden: bool,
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

    fn update(&mut self, event: &Event, shell: &mut Shell<'_, Msg>) -> bool {
        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            if !self.hidden && !self.pressed && self.touches == 0 {
                let deadline = *self.deadline.get_or_insert(*now + TIMEOUT);
                if *now >= deadline {
                    self.hidden = true;
                } else {
                    shell.request_redraw_at(deadline);
                }
            }
        } else if self.input(event) {
            self.deadline = None;
            if self.hidden {
                self.hidden = false;
                shell.request_redraw();
                // A wake-up press may reach the grid but never a hidden control.
                return !matches!(
                    event,
                    Event::Mouse(Mouse::ButtonPressed(_))
                        | Event::Touch(touch::Event::FingerPressed { .. })
                );
            }
            if !self.pressed && self.touches == 0 {
                shell.request_redraw_at(Instant::now());
            }
        }
        !self.hidden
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
        if self.pinned || state.update(event, shell) {
            if matches!(event, Event::Window(window::Event::RedrawRequested(_))) {
                self.slot.begin_layout();
            }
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
        if tree.state.downcast_ref::<State>().hidden {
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
        if !tree.state.downcast_ref::<State>().hidden {
            self.content.as_widget().draw(
                &tree.children[0],
                renderer,
                theme,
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
        if tree.state.downcast_ref::<State>().hidden {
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
