use super::{Size, Step, Task, window};
use iced::window::raw_window_handle::RawWindowHandle;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSEvent, NSEventModifierFlags, NSEventType};
use std::time::Duration;

const MOVES: u32 = 50;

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
    let RawWindowHandle::AppKit(handle) = handle else {
        return None;
    };
    let windows = NSApplication::sharedApplication(MainThreadMarker::new()?).windows();
    let (window, view) = (0..windows.count()).find_map(|index| {
        let window = windows.objectAtIndex(index);
        let view = window.contentView()?;
        std::ptr::eq(std::ptr::from_ref(&*view).cast(), handle.ns_view.as_ptr())
            .then_some((window, view))
    })?;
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
