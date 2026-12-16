use super::{Message, Size, Step, Task, chrome, settle, window};
use crate::platform::work_area;
use uikit::window::frame;
use uikit::{Point, Rectangle};

const RESIZE_RETRIES: u8 = 6;
const FULLSCREEN_RETRIES: u8 = 16;

pub(super) fn check_corner(id: window::Id, size: Size) -> Task<Step> {
    work_area::query(id, size).then(move |(position, area)| {
        let (Some(position), Some(area)) = (position, area) else {
            return Task::none();
        };
        let right = area.x + area.width - position.x - size.width + frame::INSET;
        let bottom = area.y + area.height - position.y - size.height + frame::INSET;
        if (right - 8.0).abs() <= 1.0 && (bottom - 8.0).abs() <= 1.0 {
            Task::none()
        } else {
            Task::done(Step::PlacementFailed(format!(
                "expected 8 px at the right and bottom of {size:?}, got {right} and {bottom}"
            )))
        }
    })
}

pub(super) fn expand_from_corner(id: window::Id, mini: Size, restored: Size) -> Task<Step> {
    work_area::query(id, mini).then(move |(position, area)| {
        let (Some(_), Some(area)) = (position, area) else {
            if cfg!(any(target_os = "macos", windows)) {
                return Task::done(Step::PlacementFailed("missing native work area".into()));
            }
            // Wayland leaves placement to the compositor.
            return Task::done(Step::App(Message::Mini)).chain(settle());
        };
        let corner = Point::new(
            (area.x + area.width - mini.width).floor(),
            (area.y + area.height - mini.height).floor(),
        );
        let expand = window::move_to(id, corner)
            .chain(settle().discard())
            .chain(window::position(id).map(move |actual| {
                if actual.is_some_and(|p| p.distance(corner) <= 2.0) {
                    Step::App(Message::Mini)
                } else {
                    Step::PlacementFailed(format!("{actual:?} expected {corner:?}"))
                }
            }))
            .chain(check(id, area, restored, RESIZE_RETRIES));
        let green = || Task::done(Step::App(Message::Window(chrome::Action::ToggleFullscreen)));
        expand
            .chain(green())
            .chain(check_fullscreen(id, FULLSCREEN_RETRIES))
            .chain(Task::done(Step::App(Message::Mini)))
            .chain(check(
                id,
                area.expand(frame::INSET),
                mini,
                FULLSCREEN_RETRIES,
            ))
            .chain(Task::done(Step::App(Message::Mini)))
            .chain(check_fullscreen(id, FULLSCREEN_RETRIES))
            .chain(green())
            .chain(check(id, area, restored, FULLSCREEN_RETRIES))
            .chain(settle())
    })
}

fn check_fullscreen(id: window::Id, retries: u8) -> Task<Step> {
    settle().discard().chain(window::mode(id).then(move |mode| {
        #[cfg(target_os = "macos")]
        let native = window::run(id, |handle| {
            use objc2_app_kit::NSWindowStyleMask;
            let handle = handle.window_handle().ok()?.as_raw();
            let (window, _) = crate::platform::macos::content_view(handle)?;
            Some(window.styleMask().contains(NSWindowStyleMask::FullScreen))
        });
        #[cfg(windows)]
        let native = window::monitor_size(id).then(move |monitor| {
            window::size(id).map(move |size| monitor.map(|screen| matches_size(size, screen)))
        });
        #[cfg(not(any(target_os = "macos", windows)))]
        let native = Task::done(Some(true));
        native.then(move |active| {
            if mode == window::Mode::Fullscreen && active == Some(true) {
                Task::none()
            } else if retries > 0 {
                check_fullscreen(id, retries - 1)
            } else {
                Task::done(Step::PlacementFailed(format!(
                    "expected native fullscreen, got {mode:?} (active: {active:?})"
                )))
            }
        })
    }))
}

fn matches_size(size: Size, target: Size) -> bool {
    (size.width - target.width).abs() <= 1.0 && (size.height - target.height).abs() <= 1.0
}

fn check(id: window::Id, area: Rectangle, target: Size, retries: u8) -> Task<Step> {
    settle().discard().chain(window::size(id).then(move |size| {
        window::position(id).then(move |origin| {
            let bounds = origin.map(|p| Rectangle::new(p, size));
            let inside = bounds.is_some_and(|r| r.is_within(&area.expand(1.0)));
            #[cfg(target_os = "macos")]
            let windowed = crate::platform::macos::windowed(id);
            #[cfg(not(target_os = "macos"))]
            let windowed = window::mode(id).map(|mode| mode == window::Mode::Windowed);
            windowed.then(move |restored| {
                if restored && matches_size(size, target) && inside {
                    Task::none()
                } else if retries > 0 {
                    check(id, area, target, retries - 1)
                } else {
                    Task::done(Step::PlacementFailed(format!(
                        "{bounds:?} expected {target:?} inside {area:?} (windowed: {restored})"
                    )))
                }
            })
        })
    }))
}
