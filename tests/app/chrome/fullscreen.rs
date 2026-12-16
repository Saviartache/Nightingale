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

#[cfg(windows)]
#[tokio::test]
async fn windows_suspends_maximization_while_fullscreen() {
    use iced_runtime::window::Action::{Maximize, Run};

    let mut window = opened();
    let id = window.id().unwrap();
    let restored = window.full_size;
    let work = Size::new(1920.0, 1040.0);
    let _ = window.update(Action::Resized(work));
    let _ = window.update(Action::Maximized(work, true));

    let mut enter = into_stream(window.update(Action::ToggleFullscreen)).unwrap();
    assert!(matches!(enter.next().await, Some(WindowAction(Maximize(w, false))) if w == id));
    assert!(matches!(
        enter.next().await,
        Some(WindowAction(SetMode(w, window::Mode::Fullscreen))) if w == id
    ));
    assert!(matches!(enter.next().await, Some(WindowAction(Run(w, _))) if w == id));
    let _ = window.update(Action::Resized(Size::new(1920.0, 1080.0)));
    assert_mode(
        window.update(Action::ToggleFullscreen),
        id,
        window::Mode::Windowed,
    )
    .await;

    let mut exit = into_stream(window.update(Action::Windowed(window.revision))).unwrap();
    assert!(matches!(exit.next().await, Some(WindowAction(Maximize(w, true))) if w == id));
    assert!(matches!(exit.next().await, Some(WindowAction(Run(w, _))) if w == id));
    assert!(!window.in_fullscreen());
    assert!(window.maximized());
    assert_eq!(window.full_size, restored);
}

#[tokio::test]
async fn returning_from_mini_resumes_fullscreen_and_keeps_the_previous_maximize_state() {
    let mut window = opened();
    let area = Rectangle::with_size(Size::new(1920.0, 1040.0));
    let measure = |window: &mut Window| {
        window.update(Action::Measured(
            window.revision,
            Some(Point::ORIGIN),
            Some(area),
        ))
    };
    let restored = window.full_size;
    let _ = measure(&mut window);
    let _ = window.update(Action::Resized(area.size()));
    let _ = window.update(Action::Maximized(area.size(), true));
    let _ = window.update(Action::ToggleFullscreen);
    let _ = window.update(Action::Resized(Size::new(1920.0, 1080.0)));
    let _ = window.toggle_mini();
    let _ = window.update(Action::Windowed(window.revision));
    let _ = measure(&mut window);
    let _ = window.update(Action::Resized(frame::outer(MINI_SIZE)));
    assert!(!window.maximized());

    let _ = window.toggle_mini();
    let mut resume = into_stream(measure(&mut window)).unwrap();
    loop {
        match resume.next().await.expect("missing fullscreen request") {
            WindowAction(SetMode(_, window::Mode::Fullscreen)) => break,
            WindowAction(iced_runtime::window::Action::Maximize(_, true)) if cfg!(windows) => {
                panic!("maximizing before fullscreen would clip the window to the work area")
            }
            _ => {}
        }
    }
    assert!(window.in_fullscreen());
    let _ = window.update(Action::Windowed(window.revision));
    assert!(window.maximized());
    assert_eq!(window.full_size, restored);
}
