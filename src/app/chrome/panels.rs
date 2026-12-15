use super::*;
use crate::platform::desktop::{MINI_EQ, MINI_HEAD, SUPER_MINI_SIZE};

pub(in crate::app) struct Panels {
    pub(in crate::app) queue: bool,
    pub(in crate::app) bands: bool,
    queue_height: f32,
    restore: Option<Size>,
}

impl Default for Panels {
    fn default() -> Self {
        Self {
            queue: true,
            bands: true,
            queue_height: MINI_SIZE.height - MINI_HEAD - MINI_EQ,
            restore: None,
        }
    }
}

impl Panels {
    fn header(&self) -> f32 {
        MINI_HEAD + if self.bands { MINI_EQ } else { 0.0 }
    }

    pub(in crate::app) fn super_mini(&self) -> bool {
        self.restore.is_some()
    }

    pub(super) fn minimum(&self) -> Size {
        if self.super_mini() {
            return SUPER_MINI_SIZE;
        }
        let queue = MINI_MIN_SIZE.height - MINI_HEAD - MINI_EQ;
        let height = self.header() + if self.queue { queue } else { 0.0 };
        Size::new(MINI_MIN_SIZE.width, height)
    }
}

impl Window {
    pub(in crate::app) fn toggle_super_mini(&mut self) -> Task<Message> {
        let Some(id) = self.id().filter(|_| self.mini && !self.switching) else {
            return Task::none();
        };
        let target = self.panels.restore.take().unwrap_or_else(|| {
            self.panels.restore = Some(self.chrome.sizes[&id]);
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
        let panels = &mut self.panels;
        if panels.queue {
            panels.queue_height = (current.height - 2.0 * frame::INSET - panels.header()).max(0.0);
        }
        if queue {
            panels.queue = !panels.queue;
        } else {
            panels.bands = !panels.bands;
        }
        let mut height = panels.header();
        if panels.queue {
            height += panels.queue_height;
        }
        let target = Size::new(current.width, height + 2.0 * frame::INSET);
        self.apply_size(id, target, false)
    }
}
