use super::*;

#[test]
fn native_resize_does_not_query_or_restyle_the_borderless_window() {
    let mut window = opened();
    let area = Rectangle::with_size(Size::new(1920.0, 1080.0));
    let _ = window.update(Action::Measured(
        window.revision,
        Some(Point::ORIGIN),
        Some(area),
    ));
    for step in (0..400).chain((0..400).rev()) {
        let size = Size::new(980.0 + step as f32, 660.0 + step as f32);
        assert_eq!(window.update(Action::Resized(size)).units(), 0);
        assert_eq!(window.full_size, size);
        assert!(!window.maximized());
    }

    let restored = window.full_size;
    // macOS can still zoom the window independently of the green button.
    let _ = window.update(Action::Resized(area.size()));
    assert!(window.maximized());
    assert_eq!(window.full_size, restored);
    let _ = window.update(Action::Resized(restored));
    assert!(!window.maximized());
}

#[test]
fn a_monitor_refresh_during_drag_keeps_the_grip_and_its_bounds() {
    let mut window = opened();
    let area = Rectangle::with_size(Size::new(1600.0, 1000.0));
    let origin = Point::new(100.0, 30.0);
    let _ = window.update(Action::Measured(window.revision, Some(origin), Some(area)));
    let _ = window.update(Action::Grip(Point::new(6.0, 6.0)));
    let _ = window.update(Action::Resize);
    let limit = Size::new(1500.0, 970.0);
    for cursor in [Point::new(1700.0, 1200.0), Point::new(1080.0, 720.0)] {
        let _ = window.update(Action::Refresh);
        let refresh = window.update(Action::Measured(window.revision, Some(origin), Some(area)));
        assert_eq!(refresh.units(), 0);
        assert_eq!(window.grip_limit, Some(limit));
        assert_eq!(window.update(Action::Cursor(cursor)).units(), 1);
        let size = Size::new(cursor.x + 6.0, cursor.y + 6.0).min(limit);
        let _ = window.update(Action::Resized(size));
        assert!(window.tracking());
        assert_eq!(window.full_size, size);
    }
    let _ = window.update(Action::Release);
    assert!(!window.tracking());
    assert_eq!(window.update(Action::Cursor(Point::ORIGIN)).units(), 0);
}
