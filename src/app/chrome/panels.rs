use super::*;
use crate::platform::desktop::{MINI_EQ, MINI_HEAD, SUPER_MINI_SIZE};
use iced::time::{Duration, Instant};

const DURATION: Duration = Duration::from_millis(200);
const MIN_QUEUE: f32 = MINI_MIN_SIZE.height - MINI_HEAD - MINI_EQ;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::app) struct Heights {
    pub(in crate::app) bands: f32,
    pub(in crate::app) queue: f32,
}

impl Heights {
    fn outer(self) -> f32 {
        MINI_HEAD + self.bands + self.queue + 2.0 * frame::INSET
    }
}

struct Fold {
    start: Option<Instant>,
    from: Heights,
    visible: Heights,
    anchored: bool,
}

impl Fold {
    fn advance(&mut self, now: Instant, target: Heights) {
        let elapsed = now.saturating_duration_since(*self.start.get_or_insert(now));
        if elapsed >= DURATION {
            self.visible = target;
            return;
        }
        let t = elapsed.div_duration_f32(DURATION);
        let eased = t * t * (3.0 - 2.0 * t);
        let interpolate = |from: f32, to: f32| from + (to - from) * eased;
        self.visible = Heights {
            bands: interpolate(self.from.bands, target.bands),
            queue: interpolate(self.from.queue, target.queue),
        };
    }
}

pub(in crate::app) struct Panels {
    pub(in crate::app) queue: bool,
    pub(in crate::app) bands: bool,
    pub(in crate::app) queue_height: f32,
    fold: Option<Fold>,
    restore: Option<Size>,
}

impl Default for Panels {
    fn default() -> Self {
        Self {
            queue: true,
            bands: true,
            queue_height: MINI_SIZE.height - MINI_HEAD - MINI_EQ,
            fold: None,
            restore: None,
        }
    }
}

impl Panels {
    fn target(&self) -> Heights {
        Heights {
            bands: if self.bands { MINI_EQ } else { 0.0 },
            queue: if self.queue { self.queue_height } else { 0.0 },
        }
    }

    pub(in crate::app) fn heights(&self) -> Heights {
        self.fold
            .as_ref()
            .map_or_else(|| self.target(), |f| f.visible)
    }

    pub(in crate::app) fn animating(&self) -> bool {
        self.fold
            .as_ref()
            .is_some_and(|f| f.visible != self.target())
    }

    // Keep clipping the moving panels until the final native resize arrives.
    pub(in crate::app) fn folding_panels(&self) -> (bool, bool) {
        let Some(fold) = &self.fold else {
            return (false, false);
        };
        let target = self.target();
        (
            fold.from.bands != target.bands,
            fold.from.queue != target.queue,
        )
    }

    pub(super) fn cancel(&mut self) {
        self.fold = None;
    }

    pub(in crate::app) fn super_mini(&self) -> bool {
        self.restore.is_some()
    }

    pub(super) fn minimum(&self) -> Size {
        if self.super_mini() {
            return SUPER_MINI_SIZE;
        }
        let header = MINI_HEAD + self.target().bands;
        let height = header + if self.queue { MIN_QUEUE } else { 0.0 };
        Size::new(MINI_MIN_SIZE.width, height)
    }

    fn toggle(&mut self, queue: bool, height: f32, anchored: bool) {
        if self.queue && self.fold.is_none() {
            let header = MINI_HEAD + self.target().bands + 2.0 * frame::INSET;
            if height > header {
                self.queue_height = height - header;
            }
        }
        let from = self.heights();
        let open = if queue {
            &mut self.queue
        } else {
            &mut self.bands
        };
        *open = !*open;
        self.fold = (from != self.target()).then_some(Fold {
            start: None,
            from,
            visible: from,
            anchored,
        });
    }
}

impl Window {
    pub(in crate::app) fn toggle_super_mini(&mut self) -> Task<Message> {
        let Some(id) = self.id().filter(|_| self.mini && !self.switching) else {
            return Task::none();
        };
        let target = self.panels.restore.take().unwrap_or_else(|| {
            let mut size = self.chrome.sizes[&id];
            if self.panels.fold.is_some() {
                size.height = self.panels.target().outer();
                self.panels.cancel();
            }
            self.panels.restore = Some(size);
            frame::outer(SUPER_MINI_SIZE)
        });
        self.chrome.stop_resize();
        self.chrome.disarm_drag();
        self.apply_size(id, target, false)
    }

    pub(in crate::app) fn toggle_panel(&mut self, queue: bool) -> Task<Message> {
        if self.panels.super_mini() {
            return Task::none();
        }
        let Some(id) = self.id().filter(|_| self.mini && !self.switching) else {
            return Task::none();
        };
        let current = self.chrome.sizes[&id];
        let anchored = self.area.is_some_and(|area| self.anchored(area, current));
        self.panels.toggle(queue, current.height, anchored);
        if self.panels.animating() {
            #[cfg(target_os = "macos")]
            return crate::platform::macos::pin_surface(id, Some(anchored)).discard();
            #[cfg(not(target_os = "macos"))]
            return Task::none();
        }
        let size = Size::new(current.width, self.panels.target().outer());
        self.apply_size(id, size, false)
    }

    pub(super) fn panel_frame(&mut self, id: window::Id, now: Instant) -> Task<Message> {
        let target = self.panels.target();
        let Some(fold) = &mut self.panels.fold else {
            return Task::none();
        };
        if fold.visible == target {
            return Task::none();
        }
        fold.advance(now, target);
        let current = self.chrome.sizes[&id];
        let mut height = fold.visible.outer();
        if fold.visible != target {
            height = height.round();
            // Grow only as new content is revealed. Transparent windows can reuse
            // the existing surface throughout a collapse or a quick reversal.
            if height == current.height || (!cfg!(windows) && height < current.height) {
                return Task::none();
            }
        }
        let size = self.fit(Size::new(current.width, height));
        let task = self.apply_size(id, size, false);
        self.confirm_panel_size(id, current);
        task
    }

    pub(super) fn confirm_panel_size(&mut self, id: window::Id, size: Size) {
        let Some((height, _)) = self.folding_frame() else {
            return;
        };
        if self.panels.animating() {
            return;
        }
        // A width change is an external resize. For height-only events wait for
        // the final frame, allowing for rounding to physical pixels.
        let target = self.fit(Size::new(size.width, height).max(self.chrome.min_size));
        if size.width != self.chrome.sizes[&id].width || (size.height - target.height).abs() < 1.0 {
            self.panels.cancel();
        }
    }

    pub(in crate::app) fn folding_frame(&self) -> Option<(f32, bool)> {
        let fold = self.panels.fold.as_ref()?;
        Some((fold.visible.outer(), fold.anchored))
    }
}
