use super::*;
use futures::StreamExt;
use iced_runtime::{Action::Window as WindowAction, task::into_stream, window::Action::SetMode};

async fn assert_mode(task: Task<Message>, id: window::Id, expected: window::Mode) {
    let mut actions = into_stream(task).unwrap();
    assert!(matches!(
        actions.next().await,
        Some(WindowAction(SetMode(actual, mode))) if actual == id && mode == expected
    ));
}

#[tokio::test]
async fn green_button_toggles_native_fullscreen_and_preserves_windowed_size() {
    let mut window = opened();
    let id = window.id().unwrap();
    let restored = window.full_size;
    let work_area = Rectangle::new(Point::new(0.0, 25.0), Size::new(1920.0, 990.0));
    let _ = window.update(Action::Measured(
        window.revision,
        Some(Point::new(80.0, 60.0)),
        Some(work_area),
    ));
    assert_mode(
        window.update(Action::ToggleFullscreen),
        id,
        window::Mode::Fullscreen,
    )
    .await;
    let _ = window.update(Action::Resized(Size::new(1920.0, 1080.0)));
    let refresh = window.update(Action::Measured(
        window.revision,
        Some(Point::ORIGIN),
        Some(work_area),
    ));
    assert_eq!(refresh.units(), 0);
    assert!(window.maximized());
    assert_eq!(window.full_size, restored);
    assert_eq!(window.update(Action::Resize).units(), 0);
    assert_mode(
        window.update(Action::ToggleFullscreen),
        id,
        window::Mode::Windowed,
    )
    .await;
    let _ = window.update(Action::Resized(restored));
    let _ = window.update(Action::Windowed(window.revision));
    assert!(!window.maximized());
    assert_eq!(window.full_size, restored);
}

#[test]
fn native_exit_and_late_mode_events_preserve_the_current_window() {
    let mut window = opened();
    let restored = window.full_size;
    let _ = window.update(Action::ToggleFullscreen);
    let first = window.revision;
    let _ = window.update(Action::Resized(Size::new(1920.0, 1080.0)));
    let _ = window.update(Action::Resized(restored));
    let _ = window.update(Action::Windowed(first));
    assert!(!window.maximized());
    let _ = window.update(Action::ToggleFullscreen);
    assert_eq!(window.update(Action::Windowed(first)).units(), 0);
    assert!(window.in_fullscreen());
    assert_eq!(window.full_size, restored);
}
