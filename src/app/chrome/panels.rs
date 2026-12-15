use super::*;
use crate::platform::desktop::{MINI_EQ, MINI_HEAD};
use uikit::window::HEADER_HEIGHT;

pub(in crate::app) struct Panels {
    pub(in crate::app) queue: bool,
    pub(in crate::app) bands: bool,
    queue_height: f32,
}

impl Default for Panels {
    fn default() -> Self {
        Self {
            queue: true,
            bands: true,
            queue_height: MINI_SIZE.height - HEADER_HEIGHT - MINI_HEAD - MINI_EQ,
        }
    }
}

impl Panels {
    fn header(&self) -> f32 {
        HEADER_HEIGHT + MINI_HEAD + if self.bands { MINI_EQ } else { 0.0 }
    }

    pub(super) fn minimum(&self) -> Size {
        let queue = MINI_MIN_SIZE.height - HEADER_HEIGHT - MINI_HEAD - MINI_EQ;
        let height = self.header() + if self.queue { queue } else { 0.0 };
        Size::new(MINI_MIN_SIZE.width, height)
    }
}

impl Window {
    pub(in crate::app) fn toggle_panel(&mut self, queue: bool) -> Task<Message> {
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
