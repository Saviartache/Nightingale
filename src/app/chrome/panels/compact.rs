use super::*;

pub(super) struct Compact {
    start: Option<Instant>,
    from: Size,
    target: Size,
    positions: Option<(Point, Point)>,
    pub(super) anchored: bool,
    pub(super) progress: f32,
}

impl Compact {
    pub(super) fn size(&self) -> Size {
        if self.progress == 0.0 {
            return self.from;
        }
        if self.progress >= 1.0 {
            return self.target;
        }
        let size = self.from + (self.target - self.from) * self.progress;
        Size::new(size.width.round(), size.height.round())
    }

    pub(super) fn advance(&mut self, now: Instant) -> Size {
        self.progress = self.progress.max(progress(&mut self.start, now));
        self.size()
    }

    pub(super) fn arrived(&self, size: Size) -> bool {
        self.progress >= 1.0
            && (size.width - self.target.width).abs() < 1.0
            && (size.height - self.target.height).abs() < 1.0
    }
}

impl Window {
    pub(in crate::app) fn toggle_super_mini(&mut self) -> Task<Message> {
        let Some(id) = self.id().filter(|_| self.mini && !self.switching) else {
            return Task::none();
        };
        let current = self.chrome.sizes[&id];
        let anchored = self.area.is_some_and(|area| self.anchored(area, current));
        self.panels.remember_queue_height(current.height);
        let mut from = current;
        let mut expanded = current;
        if let Some(previous) = self.panels.compact.take() {
            from = previous.size();
            expanded = previous.target;
        } else if let Some(fold) = &self.panels.fold {
            from.height = fold.visible.outer();
            expanded.height = self.panels.target().outer();
        }
        let target = match self.panels.restore.take() {
            Some(size) => {
                if let Some(fold) = &mut self.panels.fold {
                    fold.from = fold.visible;
                    fold.start = None;
                }
                size
            }
            None => {
                self.panels.restore = Some(expanded);
                frame::outer(SUPER_MINI_SIZE)
            }
        };
        let target = self.fit(target.max(self.minimum(true)));
        let positions = self.position.zip(self.origin_for(from, target, false));
        self.chrome.stop_resize();
        self.chrome.disarm_drag();
        if from == target {
            self.panels.cancel();
            return self.apply_size(id, target, false);
        }
        self.panels.compact = Some(Compact {
            start: None,
            from,
            target,
            positions,
            anchored,
            progress: 0.0,
        });
        pin_surface(id, anchored)
    }

    pub(in crate::app::chrome) fn compact_origin(&self, size: Size) -> Option<Point> {
        let compact = self.panels.compact.as_ref()?;
        if compact.anchored {
            return Some(super::super::placement::mini_corner(self.area?, size));
        }
        let (from, to) = compact.positions?;
        let p = from + (to - from) * compact.progress;
        Some(Point::new(p.x.round(), p.y.round()))
    }

    pub(in crate::app) fn compact_size(&self) -> Option<Size> {
        let compact = self.panels.compact.as_ref()?;
        Some(compact.size())
    }

    pub(in crate::app) fn compact_height(&self) -> Option<f32> {
        let size = self.compact_size()?.min(self.chrome.sizes[&self.id()?]);
        Some((size.height - 2.0 * frame::INSET).max(0.0))
    }
}
