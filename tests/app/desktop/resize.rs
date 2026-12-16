use super::{Size, Step, Task, window};
use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSEventType};
use std::time::Duration;
use uikit::window::raw_window_handle::RawWindowHandle;

const MOVES: u32 = 50;

pub(super) fn check_surface(id: window::Id) -> Task<Step> {
    use crate::platform::macos::{content_view, metal_layer};
    window::run(id, |handle| {
        let (_, view) = content_view(handle.window_handle().ok()?.as_raw())?;
        let gravity = metal_layer(&view)?.contentsGravity();
        // SAFETY: The QuartzCore gravity constant is an immutable string.
        #[expect(unsafe_code, reason = "QuartzCore exports an extern static")]
        let bottom = unsafe { objc2_quartz_core::kCAGravityBottomLeft };
        Some(&*gravity == bottom)
    })
    .then(|pinned| {
        if pinned == Some(true) {
            Task::none()
        } else {
            Task::done(Step::PlacementFailed("unanchored Metal surface".into()))
        }
    })
}

pub(super) fn drag_corner(id: window::Id, start: Size, target: Size) -> Task<Step> {
    let drag = Task::stream(futures::stream::iter(0..=MOVES + 1)).then(move |step| {
        let fraction = step.min(MOVES) as f32 / MOVES as f32;
        let size = Size::new(
            (start.width + (target.width - start.width) * fraction).round(),
            (start.height + (target.height - start.height) * fraction).round(),
        );
        window::run(id, move |window| {
            let handle = window.window_handle().ok()?.as_raw();
            send_mouse(handle, step, size)
        })
        .then(|result| match result {
            Some(()) => Task::future(tokio::time::sleep(Duration::from_millis(100))).discard(),
            None => Task::done(Step::PlacementFailed("could not send mouse event".into())),
        })
    });
    drag.chain(window::size(id).then(move |size| {
        if size == target {
            Task::none()
        } else {
            Task::done(Step::PlacementFailed(format!(
                "corner drag stopped at {size:?}, expected {target:?}"
            )))
        }
    }))
}

fn send_mouse(handle: RawWindowHandle, step: u32, size: Size) -> Option<()> {
    let (window, view) = crate::platform::macos::content_view(handle)?;
    let kind = match step {
        0 => NSEventType::LeftMouseDown,
        1..=MOVES => NSEventType::LeftMouseDragged,
        _ => NSEventType::LeftMouseUp,
    };
    // Send only to the test view. AppKit's window coordinates start at the bottom left.
    let mut point = view.bounds().origin;
    point.x = f64::from(size.width) - 6.0;
    point.y = view.bounds().size.height - f64::from(size.height) + 6.0;
    let event = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
        kind,
        point,
        NSEventModifierFlags::empty(),
        f64::from(step) / 10.0,
        window.windowNumber(),
        None,
        step as isize,
        1,
        1.0,
    )?;
    match kind {
        NSEventType::LeftMouseDown => view.mouseDown(&event),
        NSEventType::LeftMouseDragged => view.mouseDragged(&event),
        _ => view.mouseUp(&event),
    }
    Some(())
}
