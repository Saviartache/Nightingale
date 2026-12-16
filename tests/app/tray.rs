use super::*;

#[test]
fn language_changes_only_the_tray_labels() {
    let english = commands(Language::En);
    let russian = commands(Language::Ru);
    assert_eq!(english[0].1, "Show Nightingale");
    assert_eq!(russian[4].1, "Выйти из Nightingale");
    for ((id, en), (other, ru)) in english.into_iter().zip(russian) {
        assert_eq!(id, other);
        assert_ne!(en, ru);
        assert!(message(Event::Item(id.into())).is_some());
    }
}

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
