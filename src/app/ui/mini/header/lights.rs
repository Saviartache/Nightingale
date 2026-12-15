use super::{Msg, TRAFFIC_LIGHT_SIZE, View, gap};
use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, renderer};
use iced::time::Duration;
use iced::widget::{Row, Space, button, row};
use iced::{Animation, Element, Event, Fill, Length, Rectangle, Renderer, Size, Theme, window};
use std::{cell::Cell, rc::Rc};
use uikit::window::style::TrafficLight;

pub(super) fn view(minimize: Msg) -> View<'static> {
    let opacity = Rc::new(Cell::new(0.0));
    let dot = |light: TrafficLight, msg| {
        let opacity = Rc::clone(&opacity);
        button(Space::new())
            .padding(0)
            .width(TRAFFIC_LIGHT_SIZE)
            .height(TRAFFIC_LIGHT_SIZE)
            .on_press(msg)
            .style(move |theme, status| {
                let mut style = light.style(theme, status);
                style.background = style.background.map(|bg| bg.scale_alpha(opacity.get()));
                style
            })
    };
    let buttons = row![
        dot(TrafficLight::close(), Msg::Close),
        dot(TrafficLight::minimize(), minimize)
    ]
    .width(Fill)
    .height(Fill)
    .spacing(gap::SM)
    .padding([gap::SM, 10.0]);
    Element::new(Lights { buttons, opacity })
}

struct Lights {
    buttons: Row<'static, Msg>,
    opacity: Rc<Cell<f32>>,
}

impl Widget<Msg, Theme, Renderer> for Lights {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Self>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Animation::new(false).duration(Duration::from_millis(160)))
    }

    fn children(&self) -> Vec<Tree> {
        self.buttons.children()
    }

    fn diff(&self, tree: &mut Tree) {
        self.buttons.diff(tree);
    }

    fn size(&self) -> Size<Length> {
        self.buttons.size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.buttons.layout(tree, renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.buttons.operate(tree, layout, renderer, operation);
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
        let hovered = cursor.is_over(layout.bounds());
        let fade = tree.state.downcast_mut::<Animation<bool>>();
        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            fade.go_mut(hovered, *now);
            self.opacity.set(fade.interpolate(0.0, 1.0, *now));
            if fade.is_animating(*now) {
                shell.request_redraw();
            }
        } else if fade.value() != hovered {
            shell.request_redraw();
        }
        self.buttons.update(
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
        self.buttons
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
        if self.opacity.get() > 0.0 {
            self.buttons
                .draw(tree, renderer, theme, style, layout, cursor, viewport);
        }
    }
}
