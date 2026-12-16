use super::{Column, Model, Msg, Page, ROW_HEIGHT, View, icons, menu, navigation};
use crate::i18n::Language;
use crate::plugins::providers::MusicProvider;
use iced::advanced::widget::{Tree, tree};
use iced::advanced::{Clipboard, Layout, Renderer as _, Shell, Widget, layout, overlay, renderer};
use iced::keyboard::{Event as KeyEvent, Key, key::Named};
use iced::mouse::{Button, Cursor, Event as Mouse, Interaction};
use iced::widget::{overlay::menu::StyleFn, stack};
use iced::{Element, Event, Fill, Length, Point, Rectangle, Renderer, Size, Theme, Vector, window};

pub(super) fn view<'a>(model: &Model, services: Vec<&'a dyn MusicProvider>) -> View<'a> {
    let rows = Column::with_children(services.iter().map(|service| {
        navigation(
            model,
            service.icon().unwrap_or(icons::MUSIC_NOTE),
            Page::Service(service.id()),
            model.config.language.provider(service.name()),
        )
    }));
    let gestures = Gestures {
        language: model.config.language,
        services,
        custom: !model.config.service_order.is_empty(),
        style: Box::new(menu::style),
    };
    stack![rows, Element::new(gestures)].into()
}

struct Gestures<'a> {
    language: Language,
    services: Vec<&'a dyn MusicProvider>,
    custom: bool,
    style: StyleFn<'static, Theme>,
}

#[derive(Default)]
struct State {
    press: Option<Press>,
    menu: menu::Menu,
}

struct Press {
    id: &'static str,
    origin: Point,
    dragged: bool,
}

impl Gestures<'_> {
    fn hit(&self, bounds: Rectangle, cursor: Cursor) -> Option<(usize, &'static str)> {
        let index = (cursor.position_in(bounds)?.y / ROW_HEIGHT) as usize;
        Some((index, self.services.get(index)?.id()))
    }

    fn press(&self, state: &mut State, bounds: Rectangle, cursor: Cursor, button: Button) -> bool {
        let Some((index, id)) = self.hit(bounds, cursor) else {
            return false;
        };
        let Some(origin) = cursor.position() else {
            return false;
        };
        match button {
            Button::Right => {
                state.press = None;
                state
                    .menu
                    .open(origin, &self.services, index, self.custom, self.language);
            }
            Button::Left => {
                state.press = Some(Press {
                    id,
                    origin,
                    dragged: false,
                });
            }
            _ => return false,
        }
        true
    }
}

impl Widget<Msg, Theme, Renderer> for Gestures<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Fill, Fill)
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.max())
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, Msg>,
        _: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        if state.menu.update(event, shell) {
            return;
        }
        let bounds = layout.bounds();
        match event {
            Event::Mouse(Mouse::ButtonPressed(button)) => {
                if !self.press(state, bounds, cursor, *button) {
                    return;
                }
            }
            Event::Mouse(Mouse::CursorMoved { .. }) => {
                let Some(press) = &mut state.press else {
                    return;
                };
                press.dragged |= cursor
                    .position()
                    .is_none_or(|p| p.distance(press.origin) > 5.0);
            }
            Event::Mouse(Mouse::ButtonReleased(Button::Left)) => {
                let Some(press) = state.press.take() else {
                    return;
                };
                if let Some((_, id)) = self.hit(bounds, cursor) {
                    if id != press.id {
                        shell.publish(Msg::MoveService(press.id, id));
                    } else if !press.dragged {
                        shell.publish(Msg::Navigate(Page::Service(id)));
                    }
                }
            }
            Event::Window(window::Event::Unfocused)
            | Event::Mouse(Mouse::CursorLeft)
            | Event::Keyboard(KeyEvent::KeyPressed {
                key: Key::Named(Named::Escape),
                ..
            }) if state.press.take().is_some() => {}
            _ => return,
        }
        shell.capture_event();
        shell.request_redraw();
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        _: Layout<'_>,
        _: Cursor,
        _: &Rectangle,
        _: &Renderer,
    ) -> Interaction {
        if tree.state.downcast_ref::<State>().press.is_some() {
            Interaction::Grabbing
        } else {
            Interaction::None
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        _: &renderer::Style,
        layout: Layout<'_>,
        cursor: Cursor,
        _: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let Some(press) = &tree.state.downcast_ref::<State>().press else {
            return;
        };
        let Some((index, target)) = self.hit(bounds, cursor) else {
            return;
        };
        if press.id != target {
            let top = bounds.y + index as f32 * ROW_HEIGHT;
            let y = if press.origin.y < top {
                top + ROW_HEIGHT - 2.0
            } else {
                top
            };
            renderer.fill_quad(
                renderer::Quad {
                    bounds: Rectangle {
                        y,
                        height: 2.0,
                        ..bounds
                    },
                    ..Default::default()
                },
                theme.palette().primary,
            );
        }
    }

    fn overlay<'a>(
        &'a mut self,
        tree: &'a mut Tree,
        _: Layout<'a>,
        _: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'a, Msg, Theme, Renderer>> {
        let state = tree.state.downcast_mut::<State>();
        state.menu.overlay(*viewport, translation, &self.style)
    }
}
