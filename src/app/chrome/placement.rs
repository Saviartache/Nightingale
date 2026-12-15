use super::*;
use crate::platform::work_area;
use std::time::Duration;

impl Window {
    pub(super) fn measure(&mut self, id: window::Id, after_move: bool) -> Task<Message> {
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
        self.fit(frame::outer(if mini {
            self.panels.minimum()
        } else {
            MIN_SIZE
        }))
    }

    pub(super) fn outside(&self, size: Size) -> bool {
        self.area.is_some_and(|area| {
            let origin = self.position.unwrap_or_else(|| area.position());
            !Rectangle::new(origin, size).is_within(&area)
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
        let switching = std::mem::take(&mut self.switching);
        if !switching && self.maximized() {
            return Task::none();
        }
        let current = self.chrome.sizes[&id];
        let requested = match (switching, self.mini) {
            (true, true) => frame::outer(MINI_SIZE),
            (true, false) => self.full_size,
            (false, _) => current,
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
        if switching && self.mini && self.restore_maximized {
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
            if !self.mini && self.restore_maximized {
                task = task.chain(window::maximize(id, true));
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
        // Shrink before moving towards an edge. Move before growing or raising the minimum.
        let smaller = current.min(target);
        if smaller != current {
            task = task.chain(window::resize(id, smaller));
        }
        if let Some(origin) = origin.filter(|p| Some(*p) != self.position) {
            self.position = Some(origin);
            task = task.chain(window::move_to(id, origin));
        }
        if target != smaller {
            task = task.chain(window::resize(id, target));
        }
        if raise.is_some() {
            task = task.chain(window::set_min_size(id, raise));
        }
        task
    }

    fn origin_for(&self, current: Size, target: Size, center: bool) -> Option<Point> {
        let mut origin = self.position?;
        let area = self.area?;
        if center {
            // Round the delta symmetrically so an odd size change is reversible.
            origin.x += ((current.width - target.width) / 2.0).round();
            origin.y += ((current.height - target.height) / 2.0).round();
        }
        origin.x = origin.x.clamp(area.x, area.x + area.width - target.width);
        origin.y = origin.y.clamp(area.y, area.y + area.height - target.height);
        Some(origin)
    }

    pub(super) fn resize_grip(&mut self, id: window::Id) -> Task<Message> {
        self.grip_limit = self.area.map(|area| {
            let origin = self.position.unwrap_or_else(|| area.position());
            Size::new(
                (area.x + area.width - origin.x).floor(),
                (area.y + area.height - origin.y).floor(),
            )
            .max(self.chrome.min_size)
            .min(area.size())
        });
        #[cfg(target_os = "macos")]
        {
            self.chrome.start_resize(id, self.full_size);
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
