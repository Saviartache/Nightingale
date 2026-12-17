mod waveform;

use super::chrome::Panel;
use super::{Dialog, Library, Message, Model, Page, Queue, Task, chrome, equalizer};
use std::ops::Range;
use uikit::widgets::operation::{AbsoluteOffset, focus, scroll_to};

pub(super) const ROW: f32 = uikit::widgets::media::queue::COMPACT_HEIGHT;
pub(super) const LIST: &str = "mini-queue";
pub(super) const SEARCH: &str = "mini-search";

#[derive(Clone)]
pub(crate) enum Action {
    SuperMini,
    CycleBadge,
    Queue,
    Lyrics,
    Bands,
    Search,
    Query(String),
    Scroll(usize, usize),
    Current,
    Library,
    Details,
    WaveProgress(u64, std::sync::Arc<[f32]>),
    Peaks(u64, waveform::Analysis),
}

#[derive(Clone, Copy, Default)]
pub(super) enum Badge {
    #[default]
    Bitrate,
    Frequency,
    Both,
}

#[derive(Default)]
pub(super) struct State {
    pub(super) badge: Badge,
    pub(super) imports: super::library::Imports,
    pub(super) waveform: waveform::Waveform,
    pub(super) search: Option<String>,
    matches: Vec<usize>,
    pub(super) first: usize,
    pub(super) visible: usize,
    cursor: (usize, usize, bool, Option<usize>),
    layout: (usize, u64),
}

impl State {
    pub(super) fn hide(&mut self) {
        self.search = None;
        self.matches.clear();
        self.waveform.cancel();
    }

    fn filtering(&self) -> bool {
        self.search.as_ref().is_some_and(|s| !s.trim().is_empty())
    }

    pub(super) fn len(&self, queue: &Queue) -> usize {
        if self.filtering() {
            self.matches.len()
        } else {
            queue.tracks.len()
        }
    }

    pub(super) fn rank(&self, row: usize) -> usize {
        self.matches.get(row).copied().unwrap_or(row)
    }

    pub(super) fn range(&self, len: usize) -> Range<usize> {
        uikit::widgets::scroll_list::visible_range(len, self.first, self.visible.max(16), 3)
    }

    fn filter(&mut self, queue: &Queue) -> Task<Message> {
        self.matches.clear();
        if self.filtering() {
            let query = self
                .search
                .as_deref()
                .unwrap_or_default()
                .trim()
                .to_lowercase();
            self.matches.extend((0..queue.tracks.len()).filter(|&rank| {
                let Some(slot) = queue.slot(rank) else {
                    return false;
                };
                let track = &queue.tracks[slot];
                track.title.to_lowercase().contains(&query)
                    || track.artist.to_lowercase().contains(&query)
            }));
        }
        self.scroll(if self.filtering() { 0 } else { queue.rank() })
    }

    fn scroll(&mut self, row: usize) -> Task<Message> {
        self.first = row.saturating_sub(2);
        self.restore_scroll()
    }

    fn restore_scroll(&self) -> Task<Message> {
        let offset = AbsoluteOffset {
            x: 0.0,
            y: self.first as f32 * ROW,
        };
        scroll_to(LIST, offset)
    }
}

impl Model {
    pub(super) fn sync_mini(&mut self, entering: bool) -> Task<Message> {
        let queue = &self.player.queue;
        let wave = self
            .mini
            .waveform
            .sync(&self.storage, &self.player, &self.native);
        let context = queue.context.as_ref().map(|c| c.list.index);
        let cursor = (queue.rank(), queue.index, queue.shuffle, context);
        let moved = self.mini.cursor != cursor;
        let layout = (queue.tracks.len(), queue.slot_revision);
        let changed = self.mini.layout != layout;
        self.mini.cursor = cursor;
        self.mini.layout = layout;
        if entering || moved || changed && self.mini.filtering() {
            return Task::batch([wave, self.mini.filter(queue)]);
        }
        wave
    }

    pub(super) fn mini_update(
        &mut self,
        window: &mut chrome::Window,
        msg: Message,
    ) -> Task<Message> {
        match msg {
            Message::Library(Library::Pick) => self.mini_import(None),
            Message::Library(Library::Import(paths)) => self.mini_import(Some(paths)),
            Message::MiniAction(action) => self.mini_action(window, action),
            Message::FindArtist(name) if window.mini => {
                Task::batch([window.toggle_mini(), self.find_artist(name)])
            }
            Message::Escape if window.panels.super_mini() => {
                self.mini_action(window, Action::SuperMini)
            }
            Message::Equalizer(_) if window.panels.super_mini() => Task::none(),
            Message::Escape if window.panels.queue_open() && self.mini.search.is_some() => {
                self.mini_action(window, Action::Search)
            }
            Message::Escape
                if self.equalizer_focus.is_none()
                    && self.dialog.is_none()
                    && self.notice.is_none() =>
            {
                if window.panels.lyrics_open() {
                    return window.toggle_panel(Panel::Lyrics);
                }
                Task::none()
            }
            Message::Equalizer(action) => {
                let toggle = matches!(action, equalizer::Action::Toggle);
                if !toggle && self.equalizer_focus.is_none() {
                    self.equalizer_focus = Some(0);
                }
                let task = self.equalizer(action);
                if toggle && self.equalizer_focus.is_some() && !window.panels.bands {
                    return Task::batch([task, window.toggle_panel(Panel::Bands)]);
                }
                task
            }
            _ => self.update(msg),
        }
    }

    fn mini_action(&mut self, window: &mut chrome::Window, action: Action) -> Task<Message> {
        let queue = &self.player.queue;
        match action {
            Action::SuperMini => {
                self.equalizer_focus = None;
                let task = window.toggle_super_mini();
                if window.panels.queue_open() && self.mini.first > 0 {
                    return Task::batch([task, self.mini.restore_scroll()]);
                }
                return task;
            }
            Action::CycleBadge => {
                self.mini.badge = match self.mini.badge {
                    Badge::Bitrate => Badge::Frequency,
                    Badge::Frequency => Badge::Both,
                    Badge::Both => Badge::Bitrate,
                };
            }
            Action::Bands => {
                self.equalizer_focus = None;
                return window.toggle_panel(Panel::Bands);
            }
            Action::Lyrics if !self.lyrics_enabled(window.panels.lyrics_open()) => {
                return Task::none();
            }
            Action::Lyrics => return window.toggle_panel(Panel::Lyrics),
            Action::Queue => {
                let switching = window.panels.lyrics_open();
                let task = window.toggle_panel(Panel::Queue);
                if !window.panels.queue_open() {
                    return task;
                }
                if switching {
                    return Task::batch([task, self.mini.restore_scroll()]);
                }
                self.mini.search = None;
                return Task::batch([task, self.mini.filter(queue)]);
            }
            Action::Current => {
                self.mini.search = None;
                return self.mini.filter(queue);
            }
            Action::Search => {
                if self.mini.search.take().is_some() {
                    return self.mini.filter(queue);
                }
                self.mini.search = Some(String::new());
                return focus(SEARCH);
            }
            Action::Query(value) if value.len() <= 512 => {
                self.mini.search = Some(value);
                return self.mini.filter(queue);
            }
            Action::Query(_) => return self.error("Слишком длинный запрос".into()),
            Action::Scroll(first, visible) => {
                self.mini.first = first;
                self.mini.visible = visible.clamp(1, 128);
            }
            Action::Library | Action::Details if window.mini => {
                self.equalizer_focus = None;
                let task = if matches!(action, Action::Details) {
                    self.show_dialog(queue.current().cloned().map(Box::new).map(Dialog::Details))
                } else {
                    self.select_page(Page::Library)
                };
                return Task::batch([window.toggle_mini(), task]);
            }
            Action::Library | Action::Details => {}
            Action::WaveProgress(ticket, prefix) => self.mini.waveform.progress(ticket, prefix),
            Action::Peaks(ticket, peaks) => self.mini.waveform.loaded(ticket, peaks),
        }
        Task::none()
    }
}
