use iced::window::raw_window_handle::RawWindowHandle;
use iced::{Point, Size, Task, window};
use objc2::{ClassType, MainThreadMarker, rc::Retained, runtime::NSObjectProtocol};
use objc2_app_kit::{NSApplication, NSScreen, NSView, NSWindow};
use objc2_quartz_core::{
    CALayer, CAMetalLayer, CATransaction, kCAGravityBottomLeft, kCAGravityResize, kCAGravityTopLeft,
};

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
