use super::*;
use uikit::widgets::operation::{AbsoluteOffset, scroll_to};

#[cfg(test)]
#[path = "../../../tests/app/fullscreen.rs"]
mod tests;

pub(in crate::app) const QUEUE_ROW: f32 = uikit::widgets::media::queue::OVERLAY_HEIGHT;
pub(in crate::app) const QUEUE_ID: &str = "fullscreen-queue";
const INITIAL_ROWS: usize = 32;

#[derive(Clone)]
pub(crate) enum Action {
    ToggleQueue,
    ToggleLyrics,
    ToggleEffects,
    Scroll(usize, usize),
}

#[derive(Default, PartialEq)]
enum Sidebar {
    #[default]
    Closed,
    Queue,
    Lyrics,
}

#[derive(Default)]
pub(super) struct Screen {
    track: Option<String>,
    sidebar: Sidebar,
    pub(super) effects_open: bool,
    queue_rank: usize,
    pub(super) first: usize,
    pub(super) visible: usize,
}

impl Screen {
    pub(super) fn open(&self) -> bool {
        self.track.is_some()
    }

    pub(super) fn sidebar_open(&self) -> bool {
        self.sidebar != Sidebar::Closed
    }

    pub(super) fn queue_open(&self) -> bool {
        self.sidebar == Sidebar::Queue
    }

    pub(super) fn lyrics_open(&self) -> bool {
        self.sidebar == Sidebar::Lyrics
    }

    fn focus_track(&mut self, rank: usize) -> Task<Message> {
        if !self.queue_open() {
            return Task::none();
        }
        self.queue_rank = rank;
        self.first = rank.saturating_sub(2);
        let offset = AbsoluteOffset {
            x: 0.0,
            y: self.first as f32 * QUEUE_ROW,
        };
        scroll_to(QUEUE_ID, offset)
    }

    fn reset(&mut self, track: Option<&Track>) {
        *self = Self {
            track: track.map(|t| t.id.clone()),
            visible: INITIAL_ROWS,
            ..Self::default()
        };
    }

    pub(super) fn range(&self, len: usize) -> std::ops::Range<usize> {
        uikit::widgets::scroll_list::visible_range(len, self.first, self.visible, 3)
    }

    pub(super) fn visible_tracks<'a>(
        &self,
        queue: &'a Queue,
    ) -> impl ExactSizeIterator<Item = &'a Track> + use<'a> {
        let visible = if self.queue_open() {
            self.range(queue.tracks.len())
        } else {
            0..0
        };
        visible.map(|rank| &queue.tracks[queue.slot(rank).unwrap_or(rank)])
    }
}

impl Model {
    pub(super) fn toggle_fullscreen(&mut self) -> Task<Message> {
        if self.fullscreen.open() {
            self.fullscreen.reset(None);
            return Task::batch([self.scroll_catalog(), self.load_art()]);
        }
        let current = self.player.queue.current();
        if current.is_none() || self.saving.closing || self.dialog.is_some() {
            return Task::none();
        }
        self.fullscreen.reset(current);
        self.load_art()
    }

    pub(super) fn screen_action(&mut self, action: Action) -> Task<Message> {
        if matches!(action, Action::ToggleLyrics)
            && !self.fullscreen.lyrics_open()
            && !self.lyrics_enabled(false)
        {
            return Task::none();
        }
        let screen = &mut self.fullscreen;
        if !screen.open() {
            return Task::none();
        }
        match action {
            Action::ToggleQueue | Action::ToggleLyrics => {
                screen.effects_open = false;
                let was_queue = screen.queue_open();
                screen.sidebar = match action {
                    Action::ToggleQueue if !was_queue => Sidebar::Queue,
                    Action::ToggleLyrics if !screen.lyrics_open() => Sidebar::Lyrics,
                    _ => Sidebar::Closed,
                };
                if !was_queue && !screen.queue_open() {
                    return Task::none();
                }
                let scroll = screen.focus_track(self.player.queue.rank());
                Task::batch([scroll, self.load_art()])
            }
            Action::ToggleEffects => {
                screen.effects_open = !screen.effects_open;
                self.equalizer_focus = None;
                if std::mem::take(&mut screen.sidebar) == Sidebar::Queue {
                    return self.load_art();
                }
                Task::none()
            }
            Action::Scroll(first, visible) => {
                let visible = visible.clamp(1, 96);
                if !screen.queue_open() || (screen.first, screen.visible) == (first, visible) {
                    return Task::none();
                }
                screen.first = first;
                screen.visible = visible;
                self.load_art()
            }
        }
    }

    pub(super) fn sync_screen(&mut self) -> Task<Message> {
        let queue = &self.player.queue;
        let Some(track) = queue.current().filter(|_| !self.saving.closing) else {
            return self.toggle_fullscreen();
        };
        let screen = &mut self.fullscreen;
        if screen.track.as_ref() != Some(&track.id) {
            screen.track = Some(track.id.clone());
        } else if !screen.queue_open() || screen.queue_rank == queue.rank() {
            return Task::none();
        }
        let scroll = screen.focus_track(queue.rank());
        Task::batch([scroll, self.load_art()])
    }
}
