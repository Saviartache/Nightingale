use super::{Msg, Player, speaker};
use crate::app::equalizer::Action;
use iced::advanced::{Layout, Shell, clipboard, layout::Limits, renderer::Headless, widget::Tree};
use iced::mouse::{Button, Cursor, Event as Mouse};
use iced::{Event, Pixels, Renderer, Size};

fn click(renderer: &Renderer, muted: bool, button: Button) -> Vec<Msg> {
    let mut icon = speaker(muted);
    let mut tree = Tree::new(icon.as_widget());
    let limits = Limits::new(Size::ZERO, Size::new(128.0, 64.0));
    let node = icon.as_widget_mut().layout(&mut tree, renderer, &limits);
    let layout = Layout::new(&node);
    let bounds = layout.bounds();
    let mut messages = Vec::new();
    for event in [Mouse::ButtonPressed(button), Mouse::ButtonReleased(button)] {
        icon.as_widget_mut().update(
            &mut tree,
            &Event::Mouse(event),
            layout,
            Cursor::Available(bounds.center()),
            renderer,
            &mut clipboard::Null,
            &mut Shell::new(&mut messages),
            &bounds,
        );
    }
    messages
}

#[tokio::test]
async fn speaker_clicks_distinguish_mute_from_equalizer_in_both_states() {
    let renderer = <Renderer as Headless>::new(uikit::font::NERD_FONT, Pixels(16.0), None)
        .await
        .expect("headless renderer for desktop tests");
    for muted in [false, true] {
        assert!(matches!(
            click(&renderer, muted, Button::Right).as_slice(),
            [Msg::Equalizer(Action::Toggle)]
        ));
        assert!(matches!(
            click(&renderer, muted, Button::Left).as_slice(),
            [Msg::Player(Player::Mute)]
        ));
        assert!(click(&renderer, muted, Button::Middle).is_empty());
    }
}
