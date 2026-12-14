use super::*;

#[test]
fn primary_click_and_explicit_show_restore_the_existing_window() {
    for event in [Event::Activated, Event::Item(SHOW.into())] {
        assert!(matches!(
            message(event),
            Some(Message::Window(Action::Show))
        ));
    }
}

#[test]
fn tray_reuses_media_keys_and_normal_shutdown() {
    for (id, expected) in [
        (PREVIOUS, MediaKey::Previous),
        (TOGGLE, MediaKey::Toggle),
        (NEXT, MediaKey::Next),
    ] {
        assert!(matches!(
            message(Event::Item(id.into())),
            Some(Message::Player(Player::Key(key))) if key == expected
        ));
    }
    assert!(matches!(
        message(Event::Item(QUIT.into())),
        Some(Message::Close)
    ));
    assert!(message(Event::Item("unknown".into())).is_none());
}
