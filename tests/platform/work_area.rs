use super::*;

#[test]
fn fractional_dpi_rounds_both_monitor_edges_inward() {
    let left = -2560.0 / 1.5;
    let top = 40.0 / 1.5;
    let area = inward(Rectangle {
        x: left,
        y: top,
        width: -left,
        height: 1040.0 / 1.5,
    })
    .unwrap();
    assert_eq!(area.position(), Point::new(-1706.0, 27.0));
    assert_eq!(area.size(), Size::new(1706.0, 693.0));
}

#[test]
fn invalid_monitors_do_not_produce_window_commands() {
    for width in [f32::NAN, f32::INFINITY, 0.0, -20.0, 0.9] {
        assert!(inward(Rectangle::with_size(Size::new(width, 720.0))).is_none());
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn monitor_choice_follows_overlap_then_distance() {
    let left = Rectangle::new(Point::new(-1080.0, -120.0), Size::new(1080.0, 1920.0));
    let right = Rectangle::with_size(Size::new(1920.0, 1080.0));
    for x in [-2500.0, -360.0] {
        let window = Rectangle::new(Point::new(x, 100.0), Size::new(540.0, 190.0));
        assert!(score(left, window) > score(right, window));
    }
}
