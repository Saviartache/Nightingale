use gtk::gdk::prelude::{DisplayExtManual, MonitorExt};
use gtk::gdk::{Display, Rectangle as GdkRectangle};
use gtk::glib::MainContext;
use std::time::Duration;
use uikit::{Point, Rectangle, Size, Task, window};

pub(super) fn query(
    id: window::Id,
    position: Option<Point>,
    size: Size,
) -> Task<Option<Rectangle>> {
    let Some(position) = position.filter(|_| gtk::is_initialized()) else {
        return Task::done(None);
    };
    let bounds = Rectangle::new(position, size);
    window::scale_factor(id).then(move |scale| {
        Task::future(async move {
            // The tray owns GTK. Its loop may be unavailable even after gtk::init.
            let mut query = MainContext::default().spawn(async move { x11(bounds, scale) });
            match tokio::time::timeout(Duration::from_millis(100), &mut query).await {
                Ok(result) => result.ok().flatten(),
                Err(_) => {
                    query.abort();
                    None
                }
            }
        })
    })
}

fn x11(bounds: Rectangle, scale: f32) -> Option<Rectangle> {
    if !gtk::is_initialized_main_thread() || !scale.is_finite() || scale <= 0.0 {
        return None;
    }
    let display = Display::default()?;
    if !display.backend().is_x11() {
        return None;
    }
    let (monitor, ratio, _) = (0..display.n_monitors())
        .filter_map(|index| display.monitor(index))
        .map(|monitor| {
            // GTK and winit may use different logical units on the same X11 desktop.
            let ratio = monitor.scale_factor() as f32 / scale;
            let screen = logical(monitor.geometry(), ratio);
            (monitor, ratio, super::score(screen, bounds))
        })
        .max_by(|a, b| a.2.total_cmp(&b.2))?;
    Some(logical(monitor.workarea(), ratio))
}

fn logical(area: GdkRectangle, ratio: f32) -> Rectangle {
    Rectangle {
        x: area.x() as f32 * ratio,
        y: area.y() as f32 * ratio,
        width: area.width() as f32 * ratio,
        height: area.height() as f32 * ratio,
    }
}
