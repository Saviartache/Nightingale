use super::{Msg, Player, View, icons, speaker};
use crate::app::{Bootstrap, Model, Page, chrome, equalizer::Action, ui};
use crate::core::equalizer::Preset;
use crate::storage::Storage;
use iced::advanced::widget::{Id, Operation, Tree};
use iced::advanced::{Layout, Shell, clipboard, layout::Limits, renderer::Headless};
use iced::mouse::{Button, Cursor, Event as Mouse};
use iced::{Event, Pixels, Point, Rectangle, Renderer, Size};
use std::sync::Arc;
use uikit::font::glyph;

const AREA: Size = Size::new(1137.0, 762.0);

struct Target<'a>(&'a str, Option<Point>);

impl Operation for Target<'_> {
    fn traverse(&mut self, visit: &mut dyn FnMut(&mut dyn Operation)) {
        visit(self);
    }

    fn text(&mut self, _: Option<&Id>, bounds: Rectangle, text: &str) {
        if text == self.0 {
            self.1 = Some(bounds.center());
        }
    }
}

async fn renderer() -> Renderer {
    <Renderer as Headless>::new(uikit::font::NERD_FONT, Pixels(16.0), None)
        .await
        .expect("headless renderer for desktop tests")
}

fn click(
    renderer: &Renderer,
    mut view: View<'_>,
    label: &str,
    button: Button,
) -> (Point, Vec<Msg>) {
    let mut tree = Tree::new(view.as_widget());
    let limits = Limits::new(Size::ZERO, AREA);
    let widget = view.as_widget_mut();
    let node = widget.layout(&mut tree, renderer, &limits);
    let layout = Layout::new(&node);
    let mut target = Target(label, None);
    widget.operate(&mut tree, layout, renderer, &mut target);
    let point = target.1.unwrap_or_else(|| panic!("missing {label}"));
    assert!(layout.bounds().contains(point));
    let mut messages = Vec::new();
    for event in [Mouse::ButtonPressed(button), Mouse::ButtonReleased(button)] {
        let mut shell = Shell::new(&mut messages);
        widget.update(
            &mut tree,
            &Event::Mouse(event),
            layout,
            Cursor::Available(point),
            renderer,
            &mut clipboard::Null,
            &mut shell,
            &layout.bounds(),
        );
        if matches!(event, Mouse::ButtonPressed(Button::Left)) {
            assert!(shell.is_event_captured(), "uncaptured click on {label}");
        }
    }
    (point, messages)
}

#[tokio::test]
async fn speaker_clicks_distinguish_mute_from_equalizer_in_both_states() {
    let renderer = renderer().await;
    for (muted, glyph) in [(false, icons::VOLUME_HIGH), (true, icons::VOLUME_OFF)] {
        let press = |button| click(&renderer, speaker(muted), &glyph.to_string(), button).1;
        assert!(matches!(
            press(Button::Right).as_slice(),
            [Msg::Equalizer(Action::Toggle)]
        ));
        assert!(matches!(
            press(Button::Left).as_slice(),
            [Msg::Player(Player::Mute)]
        ));
        assert!(press(Button::Middle).is_empty());
    }
}

#[tokio::test]
async fn equalizer_keeps_player_interactive_and_intercepts_catalog_clicks() {
    let renderer = renderer().await;
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let boot = Bootstrap::isolated(storage).unwrap();
    let (mut model, _startup) = Arc::new(boot).start().unwrap();
    let window = chrome::Window::default();
    let press = |model: &mut Model, label: &str, button| {
        let (point, messages) = click(&renderer, ui::view(model, &window), label, button);
        for message in messages {
            let _ = model.update(message);
        }
        point
    };
    let on = icons::VOLUME_HIGH.to_string();
    let off = icons::VOLUME_OFF.to_string();
    let speaker = press(&mut model, &on, Button::Right);
    assert!(model.equalizer_focus.is_some());
    let bass = press(&mut model, "31", Button::Left);
    let mid = press(&mut model, "500", Button::Left);
    assert!(bass.x > AREA.width / 2.0, "31 Hz at {bass:?}");
    assert!(bass.x < mid.x && mid.y < speaker.y);
    model.config.equalizer.select(Preset::Rock);
    press(&mut model, &glyph::UNDO.to_string(), Button::Left);
    assert_eq!(model.config.equalizer.preset, Preset::Flat);
    assert!(model.equalizer_focus.is_some());
    assert_eq!(press(&mut model, &on, Button::Left), speaker);
    assert_eq!(model.config.volume, 0.0);
    assert!(model.equalizer_focus.is_some());
    press(&mut model, &off, Button::Right);
    assert!(model.equalizer_focus.is_none());
    press(&mut model, &off, Button::Right);
    assert!(model.equalizer_focus.is_some());
    press(&mut model, &icons::STAR.to_string(), Button::Left);
    assert!(model.equalizer_focus.is_none());
    assert!(matches!(model.catalog.page, Page::Home));
    assert!(model.catalog.pending_page.is_none());
}
