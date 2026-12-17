use super::*;
use crate::platform::desktop::{MINI_EQ, SUPER_MINI_SIZE};

#[path = "chrome/fullscreen.rs"]
mod fullscreen;
#[path = "chrome/panels.rs"]
mod panels_test;

#[cfg(target_os = "macos")]
#[path = "chrome/resize.rs"]
mod resize;

#[test]
fn compact_modes_keep_eight_pixels_to_the_visible_monitor_edges() {
    let area = Rectangle::new(Point::new(-1440.0, -180.0), Size::new(1410.0, 960.0));
    let mut window = opened();
    let start = Point::new(-1320.0, -100.0);
    let check = |window: &mut Window, size: Size| {
        let size = frame::outer(size);
        let _ = window.update(Action::Resized(size));
        let position = window.position.unwrap();
        let right = position.x + size.width - frame::INSET;
        let bottom = position.y + size.height - frame::INSET;
        assert_eq!(area.x + area.width - right, 8.0);
        assert_eq!(area.y + area.height - bottom, 8.0);
        assert!(!window.outside(size));
        let _ = window.update(Action::Measured(
            window.revision,
            Some(position),
            Some(area),
        ));
        assert_eq!(window.position, Some(position));
    };
    let _ = window.toggle_mini();
    let _ = window.update(Action::Measured(window.revision, Some(start), Some(area)));
    check(&mut window, MINI_SIZE);
    let _ = window.toggle_panel(Panel::Bands);
    panels_test::finish(&mut window);
    let without_eq = Size::new(MINI_SIZE.width, MINI_SIZE.height - MINI_EQ);
    check(&mut window, without_eq);
    let _ = window.toggle_super_mini();
    panels_test::finish(&mut window);
    check(&mut window, SUPER_MINI_SIZE);
    let _ = window.toggle_super_mini();
    panels_test::finish(&mut window);
    check(&mut window, without_eq);
    let _ = window.toggle_panel(Panel::Bands);
    panels_test::finish(&mut window);
    check(&mut window, MINI_SIZE);
    let _ = window.toggle_mini();
    let _ = window.update(Action::Measured(
        window.revision,
        window.position,
        Some(area),
    ));
    assert_eq!(window.position, Some(start));
}

#[test]
fn dragging_a_mini_player_does_not_snap_it_back_on_focus_or_panel_changes() {
    let mut window = opened();
    let area = Rectangle::with_size(Size::new(1920.0, 1080.0));
    let _ = window.toggle_mini();
    let _ = window.update(Action::Measured(
        window.revision,
        Some(Point::ORIGIN),
        Some(area),
    ));
    let _ = window.update(Action::Resized(frame::outer(MINI_SIZE)));
    let dragged = Point::new(400.0, 300.0);
    let _ = window.update(Action::Moved(dragged));
    let _ = window.update(Action::Refresh);
    let _ = window.update(Action::Measured(window.revision, Some(dragged), Some(area)));
    let _ = window.toggle_panel(Panel::Queue);
    panels_test::finish(&mut window);
    assert_eq!(window.position, Some(dragged));
    let _ = window.update(Action::Resized(window.chrome.min_size));
    let _ = window.toggle_super_mini();
    assert_eq!(window.position, Some(dragged));
    panels_test::finish(&mut window);
    let tiny = frame::outer(SUPER_MINI_SIZE);
    let position = window.position.unwrap();
    assert_eq!(position.x + tiny.width - frame::INSET, 1912.0);
    assert_eq!(position.y + tiny.height - frame::INSET, 1072.0);
}

#[test]
fn expanding_a_mini_player_at_each_corner_stays_on_its_monitor() {
    let area = Rectangle::new(Point::new(-1440.0, 32.0), Size::new(1440.0, 820.0));
    let mini = frame::outer(MINI_SIZE);
    for x in [area.x, -mini.width] {
        for y in [area.y, area.y + area.height - mini.height] {
            let mut window = opened();
            let _ = window.toggle_mini();
            let _ = window.update(Action::Resized(mini));
            let _ = window.toggle_mini();
            let origin = Point::new(x, y);
            let _ = window.update(Action::Measured(window.revision, Some(origin), Some(area)));
            let target = window.full_size.min(area.size());
            assert!(Rectangle::new(window.position.unwrap(), target).is_within(&area));
        }
    }
}

#[test]
fn repeated_mode_switches_do_not_move_an_odd_sized_window() {
    let mut window = opened();
    let area = Rectangle::with_size(Size::new(1920.0, 1080.0));
    let start = Point::new(120.0, 85.0);
    let full = frame::outer(Size::new(1101.0, 723.0));
    let _ = window.update(Action::Resized(full));
    let _ = window.update(Action::Maximized(full, false));
    let mut position = Some(start);
    for size in [frame::outer(MINI_SIZE), full].repeat(3) {
        let _ = window.toggle_mini();
        let _ = window.update(Action::Measured(window.revision, position, Some(area)));
        let _ = window.update(Action::Resized(size));
        position = window.position;
    }
    assert_eq!(position, Some(start));
}

#[test]
fn tiny_work_area_limits_the_minimum_and_still_leaves_mini_layout() {
    let mut window = opened();
    let area = Rectangle::new(Point::new(100.0, 25.0), Size::new(800.0, 520.0));
    let _ = window.toggle_mini();
    let _ = window.update(Action::Resized(frame::outer(MINI_SIZE)));
    let _ = window.toggle_mini();
    let _ = window.update(Action::Measured(
        window.revision,
        Some(area.center()),
        Some(area),
    ));
    assert_eq!(window.chrome.min_size, area.size());
    assert_eq!(window.position, Some(area.position()));
    let _ = window.update(Action::Resized(area.size()));
    assert!(!window.in_mini_mode());
}

#[test]
fn a_late_measurement_cannot_reapply_a_previous_mode() {
    let mut window = opened();
    let _ = window.toggle_mini();
    let stale = window.revision;
    let _ = window.toggle_mini();
    let area = Rectangle::with_size(Size::new(720.0, 480.0));
    let task = window.update(Action::Measured(stale, Some(Point::ORIGIN), Some(area)));
    assert_eq!(task.units(), 0);
    assert_eq!(window.chrome.min_size, frame::outer(MIN_SIZE));
}

#[test]
fn a_manual_resize_stops_at_the_remaining_width_and_height() {
    let mut window = opened();
    let area = Rectangle::new(Point::new(-1600.0, 40.0), Size::new(1600.0, 960.0));
    let origin = Point::new(-1210.0, 150.0);
    let size = window.full_size;
    let _ = window.update(Action::Measured(window.revision, Some(origin), Some(area)));
    let _ = window.update(Action::Cursor(Point::new(
        size.width - 4.0,
        size.height - 4.0,
    )));
    let _ = window.update(Action::Resize);
    let limit = Size::new(1210.0, 850.0);
    assert_eq!(window.grip_limit, Some(limit));
    #[cfg(target_os = "macos")]
    assert_eq!(
        window.limit_cursor(Point::new(3000.0, 2000.0)),
        Point::new(limit.width - 4.0, limit.height - 4.0)
    );
    let _ = window.update(Action::Release);
    let _ = window.update(Action::ToggleFullscreen);
    assert!(window.grip_limit.is_none());
}

#[test]
fn a_size_without_a_desktop_origin_never_moves_the_window() {
    let mut window = opened();
    let area = Rectangle::with_size(Size::new(800.0, 540.0));
    let _ = window.update(Action::Measured(window.revision, None, Some(area)));
    assert_eq!(window.position, None);
    assert_eq!(window.chrome.min_size, area.size());
    assert_eq!(window.fit(window.full_size), area.size());
    let _ = window.toggle_mini();
    let _ = window.update(Action::Measured(window.revision, None, Some(area)));
    assert_eq!(window.position, None);
}

fn opened() -> Window {
    let mut window = Window::default();
    let _ = window.update(Action::Open(
        window::Id::unique(),
        frame::outer(DEFAULT_SIZE),
    ));
    window
}

#[test]
fn super_mini_restores_the_resized_window_and_hidden_panels_at_the_screen_edge() {
    let mut window = opened();
    let area = Rectangle::with_size(Size::new(1440.0, 900.0));
    let _ = window.toggle_mini();
    let _ = window.update(Action::Measured(
        window.revision,
        Some(Point::ORIGIN),
        Some(area),
    ));
    let _ = window.update(Action::Resized(frame::outer(MINI_SIZE)));
    let _ = window.toggle_panel(Panel::Bands);
    panels_test::finish(&mut window);
    let resized = frame::outer(Size::new(460.0, 390.0));
    let _ = window.update(Action::Resized(resized));
    let _ = window.toggle_super_mini();
    panels_test::finish(&mut window);
    let tiny = frame::outer(crate::platform::desktop::SUPER_MINI_SIZE);
    assert_eq!(window.chrome.min_size, tiny);
    let _ = window.update(Action::Resized(tiny));
    let corner = |size: Size| Point::new(area.width - size.width, area.height - size.height);
    window.position = Some(corner(tiny));
    let _ = window.toggle_super_mini();
    panels_test::finish(&mut window);
    assert!(!window.panels.bands && window.panels.queue_open());
    assert_eq!(window.position, Some(corner(resized)));
}

#[test]
fn mini_preserves_the_last_restored_size_and_maximized_state() {
    let mut window = opened();
    let restored = frame::outer(Size::new(998.0, 692.0));
    let _ = window.update(Action::Resized(restored));
    let _ = window.update(Action::Maximized(restored, false));
    let zoomed = Size::new(1920.0, 1080.0);
    let _ = window.update(Action::Measured(
        window.revision,
        Some(Point::ORIGIN),
        Some(Rectangle::with_size(zoomed)),
    ));
    let _ = window.update(Action::Resized(zoomed));
    let _ = window.update(Action::Maximized(zoomed, true));
    assert!(window.maximized());

    let _ = window.toggle_mini();
    assert!(window.mini);
    assert!(!window.maximized());
    assert_eq!(window.chrome.min_size, frame::outer(MINI_MIN_SIZE));
    let _ = window.update(Action::Resized(frame::outer(MINI_SIZE)));
    let _ = window.update(Action::Maximized(zoomed, true));
    assert_eq!(window.update(Action::ToggleFullscreen).units(), 0);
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
