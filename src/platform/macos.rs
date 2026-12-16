use objc2::{ClassType, MainThreadMarker, rc::Retained, runtime::NSObjectProtocol};
use objc2_app_kit::{NSApplication, NSScreen, NSView, NSWindow, NSWindowStyleMask};
use objc2_quartz_core::{
    CALayer, CAMetalLayer, CATransaction, kCAGravityBottomLeft, kCAGravityResize, kCAGravityTopLeft,
};
use uikit::window::raw_window_handle::RawWindowHandle;
use uikit::{Point, Size, Task, window};

pub(crate) fn content_view(
    handle: RawWindowHandle,
) -> Option<(Retained<NSWindow>, Retained<NSView>)> {
    let RawWindowHandle::AppKit(handle) = handle else {
        return None;
    };
    let windows = NSApplication::sharedApplication(MainThreadMarker::new()?).windows();
    (0..windows.count()).find_map(|index| {
        let window = windows.objectAtIndex(index);
        let view = window.contentView()?;
        std::ptr::eq(std::ptr::from_ref(&*view).cast(), handle.ns_view.as_ptr())
            .then_some((window, view))
    })
}

pub(crate) fn windowed(id: window::Id) -> Task<bool> {
    window::run(id, |handle| {
        let Some((window, _)) = handle
            .window_handle()
            .ok()
            .and_then(|h| content_view(h.as_raw()))
        else {
            return false;
        };
        // winit reports Windowed as soon as exit starts. It restores the
        // borderless style only after AppKit finishes the Space transition.
        !window
            .styleMask()
            .intersects(NSWindowStyleMask::Titled | NSWindowStyleMask::FullScreen)
    })
}

// A rapid exit can be queued by winit until windowDidEnterFullScreen.
// AppKit may ignore a toggle inside that callback even though winit records
// Windowed. Reconcile only that mismatch on a subsequent event-loop turn.
pub(crate) fn confirm_exit(id: window::Id) -> Task<()> {
    check_exit(id, 30)
}

fn check_exit(id: window::Id, retries: u8) -> Task<()> {
    window::mode(id).then(move |mode| match mode {
        window::Mode::Fullscreen if retries > 0 => {
            Task::future(async { tokio::time::sleep(std::time::Duration::from_millis(50)).await })
                .then(move |()| check_exit(id, retries - 1))
        }
        window::Mode::Windowed => window::run(id, |handle| {
            let (window, _) = content_view(handle.window_handle().ok()?.as_raw())?;
            if window.styleMask().contains(NSWindowStyleMask::FullScreen) {
                window.toggleFullScreen(None);
            }
            Some(())
        })
        .discard(),
        _ => Task::none(),
    })
}

pub(crate) fn metal_layer(view: &NSView) -> Option<Retained<CALayer>> {
    let root = view.layer()?;
    if root.isKindOfClass(CAMetalLayer::class()) {
        return Some(root);
    }
    // SAFETY: AppKit owns this layer tree and we only read it on the main thread.
    #[expect(unsafe_code, reason = "QuartzCore exposes sublayers as unsafe")]
    let layers = unsafe { root.sublayers()? };
    (0..layers.count())
        .map(|index| layers.objectAtIndex(index))
        .find(|layer| layer.isKindOfClass(CAMetalLayer::class()))
}

// Keep the last Metal drawable at its original scale until the next one is ready.
pub(crate) fn pin_surface(id: window::Id, bottom: Option<bool>) -> Task<Option<()>> {
    window::run(id, move |handle| {
        let (_, view) = content_view(handle.window_handle().ok()?.as_raw())?;
        let layer = metal_layer(&view)?;
        // SAFETY: These are immutable QuartzCore string constants.
        #[expect(unsafe_code, reason = "QuartzCore extern statics")]
        let gravity = unsafe {
            match bottom {
                Some(true) => kCAGravityBottomLeft,
                Some(false) => kCAGravityTopLeft,
                None => kCAGravityResize,
            }
        };
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        layer.setContentsGravity(gravity);
        CATransaction::commit();
        Some(())
    })
}

// Commit both edges of the borderless window together, before the next redraw.
pub(crate) fn set_frame(id: window::Id, origin: Point, size: Size) -> Task<Option<()>> {
    window::run(id, move |handle| {
        let (window, _) = content_view(handle.window_handle().ok()?.as_raw())?;
        let screens = NSScreen::screens(MainThreadMarker::new()?);
        let top = screens.firstObject()?.frame().size.height;
        let mut frame = window.frame();
        frame.origin.x = f64::from(origin.x);
        frame.origin.y = top - f64::from(origin.y) - f64::from(size.height);
        frame.size.width = f64::from(size.width);
        frame.size.height = f64::from(size.height);
        window.setFrame_display(frame, false);
        Some(())
    })
}
