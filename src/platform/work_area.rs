use uikit::{Point, Rectangle, Size, Task, window};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(test)]
#[path = "../../tests/platform/work_area.rs"]
mod tests;

pub(crate) fn query(id: window::Id, size: Size) -> Task<(Option<Point>, Option<Rectangle>)> {
    window::position(id).then(move |position| {
        native(id, position, size).then(move |area| match area.and_then(inward) {
            Some(area) => Task::done((position, Some(area))),
            // A monitor size alone gives no desktop offset. Leave placement to the compositor.
            None => window::monitor_size(id)
                .map(|size| (None, size.map(Rectangle::with_size).and_then(inward))),
        })
    })
}

fn inward(area: Rectangle) -> Option<Rectangle> {
    let x = area.x.ceil();
    let y = area.y.ceil();
    let width = (area.x + area.width).floor() - x;
    let height = (area.y + area.height).floor() - y;
    if !width.is_finite() || !height.is_finite() || width < 1.0 || height < 1.0 {
        return None;
    }
    Some(Rectangle::new(Point::new(x, y), Size::new(width, height)))
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn score(screen: Rectangle, bounds: Rectangle) -> f32 {
    screen.intersection(&bounds).map_or_else(
        || -screen.distance(bounds.center()),
        |overlap| overlap.area(),
    )
}

#[cfg(target_os = "linux")]
use linux::query as native;

#[cfg(target_os = "macos")]
fn native(id: window::Id, position: Option<Point>, size: Size) -> Task<Option<Rectangle>> {
    use objc2::MainThreadMarker;
    use objc2_app_kit::NSScreen;

    window::run(id, move |_| {
        let screens = NSScreen::screens(MainThreadMarker::new()?);
        // AppKit measures upwards from the primary display's bottom edge.
        let height = screens.firstObject()?.frame().size.height;
        let logical = |x: f64, y: f64, w: f64, h: f64| Rectangle {
            x: x as f32,
            y: (height - y - h) as f32,
            width: w as f32,
            height: h as f32,
        };
        let bounds = Rectangle::new(position?, size);
        let screen = (0..screens.count())
            .map(|i| screens.objectAtIndex(i))
            .map(|screen| {
                let r = screen.frame();
                let frame = logical(r.origin.x, r.origin.y, r.size.width, r.size.height);
                (screen, score(frame, bounds))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1))?
            .0;
        let r = screen.visibleFrame();
        Some(logical(r.origin.x, r.origin.y, r.size.width, r.size.height))
    })
}

#[cfg(windows)]
fn native(id: window::Id, _: Option<Point>, _: Size) -> Task<Option<Rectangle>> {
    use window::raw_window_handle::RawWindowHandle;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
    };

    window::scale_factor(id).then(move |scale| {
        window::run(id, move |window| {
            let RawWindowHandle::Win32(handle) = window.window_handle().ok()?.as_raw() else {
                return None;
            };
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            // SAFETY: window::run lends a live HWND and info is a sized, writable MONITORINFO.
            #[expect(unsafe_code, reason = "Win32 monitor query")]
            unsafe {
                let hwnd = HWND(handle.hwnd.get() as *mut _);
                let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
                if !GetMonitorInfoW(monitor, &mut info).as_bool() {
                    return None;
                }
            }
            let r = info.rcWork;
            Some(Rectangle {
                x: r.left as f32 / scale,
                y: r.top as f32 / scale,
                width: (r.right - r.left) as f32 / scale,
                height: (r.bottom - r.top) as f32 / scale,
            })
        })
    })
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
fn native(_: window::Id, _: Option<Point>, _: Size) -> Task<Option<Rectangle>> {
    Task::done(None)
}
