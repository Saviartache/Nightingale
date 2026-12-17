use super::*;
use crate::platform::desktop::MINI_HEAD;
use uikit::time::{Duration, Instant};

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
fn super_mini_animates_both_dimensions_and_reverses_at_the_current_frame() {
    let mut window = mini(MINI_SIZE);
    let origin = window.position.unwrap();
    let full = frame::outer(MINI_SIZE);
    let tiny = frame::outer(SUPER_MINI_SIZE);
    let halfway = Size::new(
        ((full.width + tiny.width) * 0.5).round(),
        ((full.height + tiny.height) * 0.5).round(),
    );
    let middle = origin + (full - halfway).into();
    for (entering, end) in [(true, tiny), (false, full)] {
        let before = window.position;
        let _ = window.toggle_super_mini();
        assert_eq!(window.panels.super_mini(), entering);
        assert!(window.panels.animating());
        assert_eq!(window.position, before);
        advance(&mut window, Duration::from_millis(100));
        assert_eq!(window.position, Some(middle));
        assert_eq!(window.folding_frame(), Some((halfway.height, true)));
        let _ = window.update(Action::Measured(window.revision, before, window.area));
        assert_eq!(window.position, Some(middle));
        let _ = window.update(Action::Resized(halfway));
        let _ = window.toggle_super_mini();
        assert_eq!(window.folding_frame(), Some((halfway.height, true)));
        assert_eq!(window.position, Some(middle));
        let _ = window.toggle_super_mini();
        finish(&mut window);
        assert_eq!(window.position, Some(origin + (full - end).into()));
        let _ = window.update(Action::Resized(end));
        assert!(window.folding_frame().is_none());
    }
}

#[test]
fn lyrics_share_the_resized_queue_fold_and_suspend_in_super_mini() {
    let size = Size::new(380.0, 600.0);
    let mut window = mini(size);
    let _ = window.toggle_panel(Panel::Lyrics);
    assert!(window.panels.lyrics_open() && !window.panels.queue_open());
    assert!(!window.panels.animating());
    assert_eq!(
        window.panels.heights().queue,
        size.height - MINI_HEAD - MINI_EQ
    );
    let _ = window.toggle_panel(Panel::Lyrics);
    assert!(!window.panels.lyrics_open() && !window.panels.queue_open());
    advance(&mut window, Duration::from_millis(100));
    let half = window.panels.heights();
    assert_eq!(half.queue, (size.height - MINI_HEAD - MINI_EQ) / 2.0);
    let _ = window.toggle_panel(Panel::Queue);
    assert!(window.panels.queue_open() && !window.panels.lyrics_open());
    assert_eq!(window.panels.heights(), half);
    let _ = window.toggle_panel(Panel::Lyrics);
    assert_eq!(window.panels.heights(), half);
    finish(&mut window);
    assert_eq!(window.panels.heights().queue, half.queue * 2.0);
    let _ = window.toggle_super_mini();
    assert!(!window.panels.lyrics_open());
    finish(&mut window);
    let _ = window.update(Action::Resized(frame::outer(SUPER_MINI_SIZE)));
    let _ = window.toggle_panel(Panel::Queue);
    let _ = window.toggle_super_mini();
    assert!(window.panels.lyrics_open() && !window.panels.queue_open());
    finish(&mut window);
    assert_eq!(window.panels.heights().queue, half.queue * 2.0);
}

#[test]
fn opening_grows_the_window_with_the_panel_even_when_resize_events_lag() {
    for panel in [Panel::Queue, Panel::Bands] {
        let mut window = mini(MINI_SIZE);
        let full = frame::outer(MINI_SIZE);
        let bottom = window.position.unwrap().y + full.height;
        let _ = window.toggle_panel(panel);
        finish(&mut window);
        let closed = bottom - window.position.unwrap().y;
        let _ = window.update(Action::Resized(Size::new(full.width, closed)));

        let _ = window.toggle_panel(panel);
        assert_eq!(window.position.unwrap().y, bottom - closed);
        assert!(window.chrome.min_size.height <= closed);
        let start = Instant::now();
        let mut previous = closed;
        for ms in (0..=208).step_by(16) {
            let _ = window.update(Action::PanelFrame(start + Duration::from_millis(ms)));
            let height = bottom - window.position.unwrap().y;
            let visible = window.panels.heights();
            let drawn = MINI_HEAD + visible.bands + visible.queue + 2.0 * frame::INSET;
            assert!(
                (height - drawn).abs() <= 0.5,
                "at {ms}ms: {height} vs {drawn}"
            );
            assert!((previous..=previous + (full.height - closed) * 0.14).contains(&height));
            let _ = window.update(Action::Resized(Size::new(full.width, previous)));
            previous = height;
        }
        assert_eq!(previous, full.height);
        assert!(window.folding_frame().is_some());
        let _ = window.update(Action::Resized(full));
        assert!(window.folding_frame().is_none());
        assert_eq!(window.chrome.min_size, frame::outer(MINI_MIN_SIZE));
    }
}

#[test]
fn opening_after_dragging_keeps_the_top_edge_fixed_through_a_reversal() {
    let mut window = mini(MINI_SIZE);
    let dragged = Point::new(240.0, 130.0);
    let _ = window.update(Action::Moved(dragged));
    let _ = window.toggle_panel(Panel::Queue);
    finish(&mut window);
    let _ = window.update(Action::Resized(window.chrome.min_size));
    let _ = window.toggle_panel(Panel::Queue);
    advance(&mut window, Duration::from_millis(100));
    let (height, anchored) = window.folding_frame().unwrap();
    assert!(!anchored);
    let _ = window.update(Action::Resized(Size::new(
        frame::outer(MINI_SIZE).width,
        height,
    )));
    assert_eq!(window.position, Some(dragged));
    let _ = window.toggle_panel(Panel::Queue);
    assert_eq!(window.folding_frame(), Some((height, false)));
    finish(&mut window);
    assert_eq!(window.position, Some(dragged));
}

#[test]
fn each_panel_opens_and_closes_symmetrically_without_resizing_the_other() {
    for panel in [Panel::Queue, Panel::Bands] {
        let queue = panel == Panel::Queue;
        let mut window = mini(MINI_SIZE);
        let full = window.panels.heights();
        let _ = window.toggle_panel(panel);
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
        let _ = window.toggle_panel(panel);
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
    let _ = window.toggle_panel(Panel::Queue);
    advance(&mut window, Duration::from_millis(80));
    let part = window.panels.heights();
    let _ = window.toggle_panel(Panel::Bands);
    assert_eq!(window.panels.heights(), part);
    let _ = window.toggle_panel(Panel::Queue);
    assert_eq!(window.panels.heights(), part);
    finish(&mut window);
    let end = window.panels.heights();
    assert_eq!(end.bands, 0.0);
    assert_eq!(end.queue, size.height - MINI_HEAD - MINI_EQ);
    let _ = window.update(Action::Resized(frame::outer(Size::new(
        size.width,
        size.height - MINI_EQ,
    ))));
    let _ = window.toggle_panel(Panel::Queue);
    let _ = window.toggle_mini();
    assert!(!window.panels.animating());
    let late = Action::PanelFrame(Instant::now() + Duration::from_secs(1));
    assert_eq!(window.update(late).units(), 0);
}
