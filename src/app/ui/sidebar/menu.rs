use super::{Msg, gap, size};
use crate::plugins::providers::MusicProvider;
use iced::advanced::{Shell, overlay};
use iced::keyboard::{Event as KeyEvent, Key, key::Named};
use iced::mouse::{Button, Event as Mouse};
use iced::widget::overlay::menu;
use iced::{Event, Length, Point, Rectangle, Renderer, Theme, Vector, window};
use uikit::tokens::state::TINT_SELECTED;

#[derive(Clone)]
struct Choice(&'static str, Msg);

impl std::fmt::Display for Choice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

#[derive(Default)]
pub(super) struct Menu {
    anchor: Option<Point>,
    choices: Vec<Choice>,
    hovered: Option<usize>,
    state: menu::State,
}

impl Menu {
    pub(super) fn open(
        &mut self,
        anchor: Point,
        services: &[&dyn MusicProvider],
        index: usize,
        custom: bool,
    ) {
        let id = services[index].id();
        self.anchor = Some(anchor);
        self.hovered = None;
        self.choices.clear();
        let mut add = |name, action| self.choices.push(Choice(name, action));
        if index > 0 {
            let previous = services[index - 1];
            add("Переместить выше", Msg::MoveService(id, previous.id()));
        }
        if let Some(next) = services.get(index + 1) {
            add("Переместить ниже", Msg::MoveService(id, next.id()));
        }
        if custom {
            add("По алфавиту", Msg::ResetServiceOrder);
        }
        add("Отключить плагин", Msg::Provider(id, false));
    }

    pub(super) fn update(&mut self, event: &Event, shell: &mut Shell<'_, Msg>) -> bool {
        if self.anchor.is_none() {
            return false;
        }
        match event {
            Event::Keyboard(KeyEvent::KeyPressed { key, .. }) => match key.as_ref() {
                Key::Named(Named::ArrowDown | Named::ArrowUp) => {
                    let len = self.choices.len();
                    self.hovered = Some(if key.as_ref() == Key::Named(Named::ArrowDown) {
                        self.hovered.map_or(0, |i| (i + 1) % len)
                    } else {
                        (self.hovered.unwrap_or(0) + len - 1) % len
                    });
                }
                Key::Named(Named::Enter) => {
                    if let Some(choice) = self.hovered.and_then(|i| self.choices.get(i)) {
                        shell.publish(choice.1.clone());
                    }
                    self.anchor = None;
                }
                Key::Named(Named::Escape) => self.anchor = None,
                _ => return false,
            },
            Event::Mouse(Mouse::ButtonPressed(Button::Right) | Mouse::WheelScrolled { .. })
            | Event::Window(window::Event::Unfocused) => {
                self.anchor = None;
                shell.request_redraw();
                return false;
            }
            Event::Mouse(Mouse::ButtonPressed(_)) => self.anchor = None,
            _ => return false,
        }
        shell.capture_event();
        shell.request_redraw();
        true
    }

    pub(super) fn overlay<'a>(
        &'a mut self,
        viewport: Rectangle,
        translation: Vector,
        class: &'a menu::StyleFn<'static, Theme>,
    ) -> Option<overlay::Element<'a, Msg, Theme, Renderer>> {
        let point = self.anchor? + translation;
        let menu = menu::Menu::new(
            &mut self.state,
            &self.choices,
            &mut self.hovered,
            |choice| {
                self.anchor = None;
                choice.1
            },
            None,
            class,
        )
        .width(200.0)
        .text_size(size::TITLE)
        .padding([gap::SM, gap::MD]);
        Some(menu.overlay(point, viewport, 0.0, Length::Shrink))
    }
}

pub(super) fn style(theme: &Theme) -> menu::Style {
    let card = uikit::container::card(theme);
    menu::Style {
        border: card.border,
        background: card.background.unwrap_or(theme.palette().background.into()),
        selected_background: uikit::color::with_alpha(theme.palette().primary, TINT_SELECTED)
            .into(),
        selected_text_color: theme.palette().text,
        ..menu::default(theme)
    }
}
