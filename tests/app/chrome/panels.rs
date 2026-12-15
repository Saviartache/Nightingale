use super::*;
use crate::platform::desktop::MINI_HEAD;
use iced::time::{Duration, Instant};

fn mini(size: Size) -> Window {
    let mut window = opened();
    let _ = window.toggle_mini();
    let area = Rectangle::with_size(Size::new(1920.0, 1080.0));
    let _ = window.update(Action::Measured(
        window.revision,
        Some(Point::ORIGIN),
        Some(area),
    ));
    let _ = window.update(Action::Resized(frame::outer(size)));
    window
}

fn advance(window: &mut Window, by: Duration) {
    let start = Instant::now();
    let _ = window.update(Action::PanelFrame(start));
    let _ = window.update(Action::PanelFrame(start + by));
}

pub(super) fn finish(window: &mut Window) {
    advance(window, Duration::from_secs(1));
    assert!(!window.panels.animating());
}

#[test]
fn each_panel_opens_and_closes_symmetrically_without_resizing_the_other() {
    for queue in [true, false] {
        let mut window = mini(MINI_SIZE);
        let full = window.panels.heights();
        let _ = window.toggle_panel(queue);
        assert_eq!(window.panels.heights(), full);
        advance(&mut window, Duration::from_millis(100));
        let part = window.panels.heights();
        if queue {
            assert!(part.queue > 0.0 && part.queue < full.queue);
            assert_eq!(part.bands, full.bands);
        } else {
            assert!(part.bands > 0.0 && part.bands < full.bands);
            assert_eq!(part.queue, full.queue);
        }
        finish(&mut window);
        let end = window.panels.heights();
        assert_eq!(end.queue, if queue { 0.0 } else { full.queue });
        assert_eq!(end.bands, if queue { full.bands } else { 0.0 });

        let closed = Size::new(MINI_SIZE.width, MINI_HEAD + end.bands + end.queue);
        let _ = window.update(Action::Resized(frame::outer(closed)));
        let _ = window.toggle_panel(queue);
        assert_eq!(window.panels.heights(), end);
        advance(&mut window, Duration::from_millis(100));
        assert_eq!(window.panels.heights(), part);
        finish(&mut window);
        assert_eq!(window.panels.heights(), full);
        assert_eq!(window.chrome.min_size, frame::outer(MINI_MIN_SIZE));
    }
}

#[test]
fn interrupted_folds_preserve_custom_queue_height_and_ignore_late_frames() {
    let size = Size::new(380.0, 600.0);
    let mut window = mini(size);
    let _ = window.toggle_panel(true);
    advance(&mut window, Duration::from_millis(80));
    let part = window.panels.heights();
    let _ = window.toggle_panel(false);
    assert_eq!(window.panels.heights(), part);
    let _ = window.toggle_panel(true);
    assert_eq!(window.panels.heights(), part);
    finish(&mut window);
    let end = window.panels.heights();
    assert_eq!(end.bands, 0.0);
    assert_eq!(end.queue, size.height - MINI_HEAD - MINI_EQ);
    let _ = window.update(Action::Resized(frame::outer(Size::new(
        size.width,
        size.height - MINI_EQ,
    ))));
    let _ = window.toggle_panel(true);
    let _ = window.toggle_mini();
    assert!(!window.panels.animating());
    let late = Action::PanelFrame(Instant::now() + Duration::from_secs(1));
    assert_eq!(window.update(late).units(), 0);
}
