use super::*;
use crate::platform::desktop::{MINI_EQ, MINI_HEAD, SUPER_MINI_SIZE};
use uikit::time::{Duration, Instant};

mod compact;
use compact::Compact;

const DURATION: Duration = Duration::from_millis(200);
const MIN_QUEUE: f32 = MINI_MIN_SIZE.height - MINI_HEAD - MINI_EQ;

fn progress(start: &mut Option<Instant>, now: Instant) -> f32 {
    let elapsed = now.saturating_duration_since(*start.get_or_insert(now));
    let t = elapsed.div_duration_f32(DURATION).min(1.0);
    t * t * (3.0 - 2.0 * t)
}

fn pin_surface(id: window::Id, anchored: bool) -> Task<Message> {
    #[cfg(target_os = "macos")]
    return crate::platform::macos::pin_surface(id, Some(anchored)).discard();
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (id, anchored);
        Task::none()
    }
}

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
        let eased = progress(&mut self.start, now);
        if eased >= 1.0 {
            self.visible = target;
            return;
        }
        let interpolate = |from: f32, to: f32| from + (to - from) * eased;
        self.visible = Heights {
            bands: interpolate(self.from.bands, target.bands),
            queue: interpolate(self.from.queue, target.queue),
        };
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::app) enum Panel {
    Queue,
    Lyrics,
    Bands,
}

pub(in crate::app) struct Panels {
    pub(in crate::app) expanded: bool,
    pub(in crate::app) show_lyrics: bool,
    pub(in crate::app) bands: bool,
    pub(in crate::app) queue_height: f32,
    fold: Option<Fold>,
    compact: Option<Compact>,
    restore: Option<Size>,
}

impl Default for Panels {
    fn default() -> Self {
        Self {
            expanded: true,
            show_lyrics: false,
            bands: true,
            queue_height: MINI_SIZE.height - MINI_HEAD - MINI_EQ,
            fold: None,
            compact: None,
            restore: None,
        }
    }
}

impl Panels {
    pub(in crate::app) fn active(&self, panel: Panel) -> bool {
        match panel {
            Panel::Queue => self.expanded && !self.show_lyrics,
            Panel::Lyrics => self.expanded && self.show_lyrics,
            Panel::Bands => self.bands,
        }
    }

    pub(in crate::app) fn queue_open(&self) -> bool {
        self.active(Panel::Queue) && !self.super_mini()
    }

    pub(in crate::app) fn lyrics_open(&self) -> bool {
        self.active(Panel::Lyrics) && !self.super_mini()
    }

    fn target(&self) -> Heights {
        Heights {
            bands: if self.bands { MINI_EQ } else { 0.0 },
            queue: if self.expanded {
                self.queue_height
            } else {
                0.0
            },
        }
    }

    pub(in crate::app) fn heights(&self) -> Heights {
        self.fold
            .as_ref()
            .map_or_else(|| self.target(), |f| f.visible)
    }

    pub(in crate::app) fn animating(&self) -> bool {
        if let Some(compact) = &self.compact {
            return compact.progress < 1.0;
        }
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
        self.compact = None;
        self.fold = None;
    }

    pub(in crate::app) fn super_mini(&self) -> bool {
        self.restore.is_some()
    }

    pub(super) fn minimum(&self) -> Size {
        if self.compact.is_some() && self.animating() {
            return Size::new(MINI_MIN_SIZE.width, SUPER_MINI_SIZE.height);
        }
        if self.super_mini() {
            return SUPER_MINI_SIZE;
        }
        let header = MINI_HEAD + self.target().bands;
        let height = header + if self.expanded { MIN_QUEUE } else { 0.0 };
        Size::new(MINI_MIN_SIZE.width, height)
    }

    fn remember_queue_height(&mut self, height: f32) {
        if self.expanded && !self.super_mini() && self.fold.is_none() && self.compact.is_none() {
            let header = MINI_HEAD + self.target().bands + 2.0 * frame::INSET;
            if height > header {
                self.queue_height = height - header;
            }
        }
    }

    fn toggle(&mut self, panel: Panel, height: f32, anchored: bool) -> bool {
        self.remember_queue_height(height);
        let from = self.heights();
        let opening = !self.active(panel);
        if panel == Panel::Bands {
            self.bands = opening;
        } else {
            self.show_lyrics = panel == Panel::Lyrics;
            if self.expanded == opening {
                // Switching tabs leaves the current fold and native size untouched.
                return false;
            }
            self.expanded = opening;
        }
        self.fold = (from != self.target()).then_some(Fold {
            start: None,
            from,
            visible: from,
            anchored,
        });
        true
    }
}

impl Window {
    pub(in crate::app) fn toggle_panel(&mut self, panel: Panel) -> Task<Message> {
        if self.panels.super_mini() || self.panels.compact.is_some() {
            return Task::none();
        }
        let Some(id) = self.id().filter(|_| self.mini && !self.switching) else {
            return Task::none();
        };
        let current = self.chrome.sizes[&id];
        let anchored = self.area.is_some_and(|area| self.anchored(area, current));
        if !self.panels.toggle(panel, current.height, anchored) {
            return Task::none();
        }
        if self.panels.animating() {
            return pin_surface(id, anchored);
        }
        let size = Size::new(current.width, self.panels.target().outer());
        self.apply_size(id, size, false)
    }

    pub(super) fn panel_frame(&mut self, id: window::Id, now: Instant) -> Task<Message> {
        let target = self.panels.target();
        if let Some(compact) = &mut self.panels.compact {
            if compact.progress >= 1.0 {
                return Task::none();
            }
            let size = compact.advance(now);
            if self.panels.restore.is_none()
                && let Some(fold) = &mut self.panels.fold
            {
                fold.advance(now, target);
            }
            let task = self.apply_size(id, size, false);
            self.confirm_panel_size(id, self.chrome.sizes[&id]);
            return task;
        }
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
        if let Some(compact) = &self.panels.compact {
            if compact.arrived(size) {
                self.panels.cancel();
            }
            return;
        }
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
        if let Some(compact) = &self.panels.compact {
            return Some((compact.size().height, compact.anchored));
        }
        let fold = self.panels.fold.as_ref()?;
        Some((fold.visible.outer(), fold.anchored))
    }
}
