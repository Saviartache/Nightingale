use super::*;
use crate::platform::work_area;
use std::time::Duration;
use uikit::layout::gap;

pub(super) fn mini_corner(area: Rectangle, size: Size) -> Point {
    // Measure the gap from the visible surface, excluding the transparent shadow.
    let area = area.expand(frame::INSET);
    Point::new(
        area.x + (area.width - size.width - gap::SM).max(0.0),
        area.y + (area.height - size.height - gap::SM).max(0.0),
    )
}

fn resize_at(id: window::Id, current: Size, target: Size, origin: Option<Point>) -> Task<Message> {
    // Shrink before moving towards an edge. Move before growing.
    let smaller = current.min(target);
    let mut task = Task::none();
    if smaller != current {
        task = window::resize(id, smaller);
    }
    if let Some(origin) = origin {
        task = task.chain(window::move_to(id, origin));
    }
    if target != smaller {
        task = task.chain(window::resize(id, target));
    }
    task
}

impl Window {
    pub(super) fn measure(&mut self, id: window::Id, after_move: bool) -> Task<Message> {
        if self.fullscreen {
            return self.check_mode(id);
        }
        self.revision = self.revision.wrapping_add(1);
        let revision = self.revision;
        let size = self.chrome.sizes[&id];
        let query = move || work_area::query(id, size);
        #[cfg(windows)]
        let query = move || {
            window::is_minimized(id).then(move |minimized| {
                if minimized == Some(true) {
                    Task::none()
                } else {
                    query()
                }
            })
        };
        // Avoid pulling a window back to the original screen during a drag.
        let query = if after_move {
            Task::future(async { tokio::time::sleep(Duration::from_millis(150)).await })
                .then(move |()| query())
        } else {
            query()
        };
        let query = query.map(move |(position, area)| {
            Message::Window(Action::Measured(revision, position, area))
        });
        let (task, handle) = query.abortable();
        self.measurement = Some(handle.abort_on_drop());
        task
    }

    pub(super) fn fit(&self, size: Size) -> Size {
        self.area.map_or(size, |area| size.min(area.size()))
    }

    pub(super) fn minimum(&self, mini: bool) -> Size {
        let minimum = self.fit(frame::outer(if mini {
            self.panels.minimum()
        } else {
            MIN_SIZE
        }));
        // Raising the native minimum too soon forces the window open in one step.
        if mini && self.panels.animating() {
            minimum.min(self.chrome.min_size)
        } else {
            minimum
        }
    }

    pub(super) fn anchored(&self, area: Rectangle, size: Size) -> bool {
        // Position updates can precede the corresponding resize event by a frame.
        if let Some((_, anchored)) = self.folding_frame() {
            return anchored;
        }
        self.mini
            && self
                .position
                .is_some_and(|p| p.distance(mini_corner(area, size)) <= 1.0)
    }

    pub(super) fn outside(&self, size: Size) -> bool {
        self.area.is_some_and(|area| {
            let origin = self.position.unwrap_or_else(|| area.position());
            !Rectangle::new(origin, size).is_within(&area) && !self.anchored(area, size)
        })
    }

    pub(super) fn place(
        &mut self,
        id: window::Id,
        position: Option<Point>,
        area: Option<Rectangle>,
    ) -> Task<Message> {
        self.position = position;
        self.area = area;
        if self.chrome.resize.is_some() {
            // Keep the grab point fixed. Apply any placement correction on release.
            self.grip_limit = self.resize_limit();
            return Task::none();
        }
        let switching = std::mem::take(&mut self.switching);
        if switching && self.mini {
            self.full_offset = position.zip(area).map(|(p, area)| p - area.position());
        }
        if !switching && self.maximized() {
            return Task::none();
        }
        let current = self.chrome.sizes[&id];
        let requested = match (switching, self.mini) {
            (true, true) => frame::outer(MINI_SIZE),
            (true, false) => self.full_size,
            // A delayed monitor query can report the bounds of an earlier frame.
            (false, _) => self.compact_size().unwrap_or(current),
        };
        self.apply_size(id, requested, switching)
    }

    pub(super) fn apply_size(
        &mut self,
        id: window::Id,
        requested: Size,
        switching: bool,
    ) -> Task<Message> {
        let current = self.chrome.sizes[&id];
        let minimum = self.minimum(self.mini);
        let target = self.fit(requested.max(minimum));
        let origin = self.origin_for(current, target, switching);
        let mut task = self.clear_limit(id);
        let toggle_maximized =
            self.restore_maximized && !(cfg!(windows) && self.restore_fullscreen);
        if switching && self.mini && toggle_maximized {
            task = task.chain(window::maximize(id, false));
        }
        let new_minimum = (switching || minimum != self.chrome.min_size).then_some(minimum);
        self.chrome.min_size = minimum;
        task = task.chain(self.apply_bounds(id, target, origin, new_minimum));
        self.sync_layout(current);
        if switching {
            let level = if self.mini {
                window::Level::AlwaysOnTop
            } else {
                window::Level::Normal
            };
            task = task.chain(window::set_level(id, level));
            if !self.mini && toggle_maximized {
                task = task.chain(window::maximize(id, true));
            }
            if !self.mini && self.restore_fullscreen {
                task = task.chain(self.toggle_fullscreen(id));
            }
        }
        task
    }

    fn apply_bounds(
        &mut self,
        id: window::Id,
        target: Size,
        origin: Option<Point>,
        minimum: Option<Size>,
    ) -> Task<Message> {
        let current = self.chrome.sizes[&id];
        let mut task = Task::none();
        let mut raise = minimum;
        if minimum.is_some_and(|min| current.min(min) == min) {
            task = window::set_min_size(id, raise.take());
        }
        let moved = origin.filter(|p| Some(*p) != self.position);
        self.position = moved.or(self.position);
        let resize = match moved {
            #[cfg(target_os = "macos")]
            Some(point) if self.folding_frame().is_some() => {
                crate::platform::macos::set_frame(id, point, target).then(move |applied| {
                    if applied.is_none() {
                        resize_at(id, current, target, moved)
                    } else {
                        Task::none()
                    }
                })
            }
            _ => resize_at(id, current, target, moved),
        };
        task = task.chain(resize);
        if raise.is_some() {
            task = task.chain(window::set_min_size(id, raise));
        }
        task
    }

    pub(super) fn origin_for(&self, current: Size, target: Size, switching: bool) -> Option<Point> {
        let mut origin = self.position?;
        let area = self.area?;
        if self.mini {
            if let Some(position) = self.compact_origin(target) {
                return Some(position);
            }
            if switching || current != target && self.panels.super_mini() {
                return Some(mini_corner(area, target));
            }
            if self.anchored(area, current) {
                return (current != target).then(|| mini_corner(area, target));
            }
        } else if switching && let Some(offset) = self.full_offset {
            origin = area.position() + offset;
        }
        origin.x = origin.x.clamp(area.x, area.x + area.width - target.width);
        origin.y = origin.y.clamp(area.y, area.y + area.height - target.height);
        Some(origin)
    }

    fn resize_limit(&self) -> Option<Size> {
        self.area.map(|area| {
            let area = if self.mini {
                area.expand(frame::INSET)
            } else {
                area
            };
            let origin = self.position.unwrap_or_else(|| area.position());
            Size::new(
                (area.x + area.width - origin.x).floor(),
                (area.y + area.height - origin.y).floor(),
            )
            .max(self.chrome.min_size)
            .min(area.size())
        })
    }

    pub(super) fn resize_grip(&mut self, id: window::Id) -> Task<Message> {
        self.grip_limit = self.resize_limit();
        #[cfg(target_os = "macos")]
        {
            self.chrome.start_resize(id, self.full_size);
            if self.mini {
                return crate::platform::macos::pin_surface(id, None).discard();
            }
            Task::none()
        }
        #[cfg(not(target_os = "macos"))]
        window::set_max_size(id, self.grip_limit)
            .chain(window::drag_resize(id, window::Direction::SouthEast))
    }

    pub(super) fn limit_cursor(&self, mut position: Point) -> Point {
        if let (Some(grip), Some(limit)) = (self.chrome.resize, self.grip_limit) {
            let delta = limit - grip.start_window_size;
            position.x = position.x.min(grip.start_mouse_pos.x + delta.width);
            position.y = position.y.min(grip.start_mouse_pos.y + delta.height);
        }
        position
    }

    pub(super) fn clear_limit(&mut self, id: window::Id) -> Task<Message> {
        if self.grip_limit.take().is_some() && !cfg!(target_os = "macos") {
            window::set_max_size(id, None)
        } else {
            Task::none()
        }
    }
}
