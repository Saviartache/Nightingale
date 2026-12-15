use super::{Message, Size, Step, Task, chrome, settle, window};
use crate::platform::work_area;
use iced::{Point, Rectangle};
use uikit::window::frame;

const RESIZE_RETRIES: u8 = 6;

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
        let native_zoom = cfg!(any(target_os = "macos", windows));
        let (Some(_), Some(area)) = (position, area) else {
            if native_zoom {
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
        if !native_zoom || matches_size(restored, area.size()) {
            return expand.chain(settle());
        }
        let zoom = || Task::done(Step::App(Message::Window(chrome::Action::Maximize)));
        expand
            .chain(zoom())
            .chain(check(id, area, area.size(), RESIZE_RETRIES))
            .chain(zoom())
            .chain(check(id, area, restored, RESIZE_RETRIES))
            .chain(settle())
    })
}

fn matches_size(size: Size, target: Size) -> bool {
    (size.width - target.width).abs() <= 1.0 && (size.height - target.height).abs() <= 1.0
}

fn check(id: window::Id, area: Rectangle, target: Size, retries: u8) -> Task<Step> {
    settle().discard().chain(window::size(id).then(move |size| {
        window::position(id).then(move |origin| {
            let bounds = origin.map(|p| Rectangle::new(p, size));
            let inside = bounds.is_some_and(|r| r.is_within(&area.expand(1.0)));
            if matches_size(size, target) && inside {
                Task::none()
            } else if retries > 0 {
                check(id, area, target, retries - 1)
            } else {
                Task::done(Step::PlacementFailed(format!(
                    "{bounds:?} expected {target:?} inside {area:?}"
                )))
            }
        })
    }))
}
