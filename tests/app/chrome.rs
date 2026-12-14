use super::*;

fn opened() -> Window {
    let mut window = Window::default();
    let _ = window.update(Action::Open(
        window::Id::unique(),
        frame::outer(DEFAULT_SIZE),
    ));
    window
}

#[test]
fn mini_preserves_the_last_restored_size_and_maximized_state() {
    let mut window = opened();
    let restored = frame::outer(Size::new(998.0, 692.0));
    let _ = window.update(Action::Resized(restored));
    let _ = window.update(Action::Maximized(restored, false));
    let _ = window.update(Action::Maximize);
    let fullscreen = Size::new(1920.0, 1080.0);
    let _ = window.update(Action::Resized(fullscreen));
    let _ = window.update(Action::Maximized(fullscreen, true));

    let _ = window.toggle_mini();
    assert!(window.mini);
    assert!(!window.maximized());
    assert_eq!(window.chrome.min_size, frame::outer(MINI_MIN_SIZE));
    let _ = window.update(Action::Resized(frame::outer(MINI_SIZE)));
    let _ = window.update(Action::Maximized(fullscreen, true));
    let _ = window.update(Action::Maximize);
    assert!(!window.maximized());

    let _ = window.toggle_mini();
    assert!(!window.mini);
    assert!(window.maximized());
    assert_eq!(window.chrome.min_size, frame::outer(MIN_SIZE));
    assert_eq!(window.full_size, restored);
}

#[test]
fn mini_layout_changes_only_when_the_window_fits_the_new_controls() {
    let mut window = opened();
    let _ = window.toggle_mini();
    assert!(!window.mini_layout);
    let _ = window.update(Action::Resized(frame::outer(DEFAULT_SIZE)));
    assert!(!window.mini_layout);
    let _ = window.update(Action::Resized(frame::outer(MINI_SIZE)));
    assert!(window.mini_layout);
    let _ = window.toggle_mini();
    assert!(window.mini_layout);
    let _ = window.update(Action::Resized(frame::outer(DEFAULT_SIZE)));
    assert!(!window.mini_layout);
}

#[test]
fn resize_does_not_schedule_a_second_catalog_layout_from_the_window_height() {
    let mut window = opened();
    let size = frame::outer(Size::new(970.0, 715.0));
    let _ = window.update(Action::Resized(size));
    assert_eq!(window.update(Action::Maximized(size, false)).units(), 0);
    assert_eq!(window.full_size, size);

    #[cfg(target_os = "macos")]
    {
        let _ = window.update(Action::Grip(Point::new(4.0, 4.0)));
        let _ = window.update(Action::Resize);
        let wider = Size::new(size.width + 75.0, size.height);
        assert_eq!(window.update(Action::Resized(wider)).units(), 0);
        assert_eq!(window.full_size, wider);
    }
}

#[test]
fn clicks_do_not_drag_and_release_disarms_the_header() {
    let mut window = opened();
    let _ = window.update(Action::Cursor(Point::new(120.0, frame::INSET + 10.0)));
    assert_eq!(window.update(Action::Press).units(), 0);
    assert!(window.tracking());
    let _ = window.update(Action::Release);
    assert!(!window.tracking());
    let moved = window.update(Action::Cursor(Point::new(300.0, 50.0)));
    assert_eq!(moved.units(), 0);
}

#[test]
fn ordinary_pointer_motion_does_not_rebuild_the_catalog() {
    let motion = Event::Mouse(mouse::Event::CursorMoved {
        position: Point::new(550.0, 310.0),
    });
    assert!(event(motion, event::Status::Ignored, window::Id::unique()).is_none());
    assert!(!opened().tracking());
}

#[test]
fn showing_from_the_tray_preserves_the_mini_player() {
    let mut window = opened();
    let id = window.id().unwrap();
    let _ = window.toggle_mini();
    let _ = window.update(Action::Minimize);
    assert!(window.update(Action::Show).units() > 0);
    assert_eq!(window.id(), Some(id));
    assert!(window.mini);
}
