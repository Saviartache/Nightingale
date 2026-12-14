#[cfg(feature = "youtube")]
mod video;

use super::*;
use iced::widget::operation::{AbsoluteOffset, scroll_to};
use std::sync::Arc;

#[cfg(test)]
#[path = "../../../tests/app/fullscreen.rs"]
mod tests;

pub(in crate::app) const QUEUE_ROW: f32 = 60.0;
const INITIAL_ROWS: usize = 32;

#[derive(Clone, Copy, PartialEq, Default)]
pub(crate) enum Panel {
    #[default]
    Artwork,
    Lyrics,
    Queue,
}

type Lines = Result<Arc<[lyrics::Line]>, String>;

#[derive(Clone)]
pub(crate) enum Action {
    Panel(Panel),
    Scroll(usize, usize),
    Lyrics(u64, Lines),
    Follow(bool),
    Mode(u64, window::Mode),
    #[cfg(feature = "youtube")]
    Video,
    #[cfg(feature = "youtube")]
    Frame(Arc<()>, Result<iced::widget::image::Handle, String>),
}

#[derive(Default)]
pub(super) struct Screen {
    track: Option<String>,
    generation: u64,
    pub(super) panel: Panel,
    pub(super) lines: Option<Lines>,
    pub(super) follow: bool,
    lyrics: Option<iced::task::Handle>,
    first: usize,
    visible: usize,
    #[cfg(feature = "youtube")]
    pub(super) video: video::Video,
}

impl Screen {
    pub(super) fn open(&self) -> bool {
        self.track.is_some()
    }

    fn reset(&mut self, track: Option<&Track>) {
        *self = Self {
            track: track.map(|t| t.id.clone()),
            generation: self.generation.wrapping_add(1),
            follow: true,
            visible: INITIAL_ROWS,
            ..Self::default()
        };
    }

    pub(super) fn range(&self, len: usize) -> std::ops::Range<usize> {
        let first = self.first.min(len.saturating_sub(self.visible));
        first.saturating_sub(3)..(first + self.visible + 3).min(len)
    }

    pub(super) fn visible_tracks<'a>(&self, queue: &'a Queue) -> &'a [Track] {
        if self.panel == Panel::Queue {
            &queue.tracks[self.range(queue.tracks.len())]
        } else {
            &[]
        }
    }
}

impl App {
    pub(super) fn check_fullscreen(&self) -> Task<Message> {
        let (Some(model), Some(id)) = (&self.model, self.window.id()) else {
            return Task::none();
        };
        let generation = model.fullscreen.generation;
        window::mode(id).map(move |mode| Message::Screen(Action::Mode(generation, mode)))
    }

    pub(super) fn toggle_fullscreen(&mut self) -> Task<Message> {
        let (Some(model), Some(id)) = (&mut self.model, self.window.id()) else {
            return Task::none();
        };
        if model.fullscreen.open() {
            model.fullscreen.reset(None);
            let restore = self.window.exit_fullscreen(id);
            let scroll = scroll_to(
                "songs",
                AbsoluteOffset {
                    x: 0.0,
                    y: model.catalog.first as f32 * super::ui::TRACK_ROW,
                },
            );
            return Task::batch([restore, scroll, model.load_art()]);
        }
        let current = model.player.queue.current();
        if current.is_none() || model.saving.closing || model.dialog.is_some() {
            return Task::none();
        }
        model.fullscreen.reset(current);
        let enter = self.window.enter_fullscreen(id);
        Task::batch([enter, model.load_art()])
    }
}

impl Model {
    pub(super) fn screen_action(&mut self, action: Action) -> Task<Message> {
        let screen = &mut self.fullscreen;
        if !screen.open() {
            return Task::none();
        }
        match action {
            Action::Mode(generation, window::Mode::Windowed) if generation == screen.generation => {
                return Task::done(Message::Escape);
            }
            Action::Panel(panel) => {
                screen.panel = if panel == screen.panel {
                    Panel::Artwork
                } else {
                    panel
                };
                return self.load_panel();
            }
            Action::Scroll(first, visible) if screen.panel == Panel::Queue => {
                let visible = visible.clamp(1, 96);
                if (screen.first, screen.visible) != (first, visible) {
                    screen.first = first;
                    screen.visible = visible;
                    return self.load_art();
                }
            }
            Action::Lyrics(ticket, result) if ticket == screen.generation => {
                screen.lyrics = None;
                screen.lines = Some(result);
            }
            Action::Follow(follow) => screen.follow = follow,
            #[cfg(feature = "youtube")]
            Action::Video => return self.toggle_video(),
            #[cfg(feature = "youtube")]
            Action::Frame(ticket, result) => {
                if let Err(error) = screen.video.receive(ticket, result) {
                    return self.error(error);
                }
            }
            _ => {}
        }
        Task::none()
    }

    fn load_panel(&mut self) -> Task<Message> {
        let screen = &mut self.fullscreen;
        match screen.panel {
            Panel::Queue => {
                screen.first = self.player.queue.index.saturating_sub(2);
                let offset = AbsoluteOffset {
                    x: 0.0,
                    y: screen.first as f32 * QUEUE_ROW,
                };
                Task::batch([scroll_to("fullscreen-queue", offset), self.load_art()])
            }
            Panel::Lyrics if screen.lines.is_none() && screen.lyrics.is_none() => {
                let Some(track) = self.player.queue.current() else {
                    return Task::none();
                };
                let online = self.providers.find(&track.provider).is_some();
                let load = lyrics::load(
                    self.storage.clone(),
                    self.client.clone(),
                    track.clone(),
                    online,
                );
                let ticket = screen.generation;
                let (task, handle) = Task::perform(load, move |result| {
                    Message::Screen(Action::Lyrics(ticket, result))
                })
                .abortable();
                screen.lyrics = Some(handle.abort_on_drop());
                Task::batch([task, self.load_art()])
            }
            _ => self.load_art(),
        }
    }

    pub(super) fn sync_screen(&mut self) -> Task<Message> {
        let current = self.player.queue.current();
        if current.is_none() || self.saving.closing {
            return Task::done(Message::Escape);
        }
        if current.map(|t| &t.id) != self.fullscreen.track.as_ref() {
            let panel = self.fullscreen.panel;
            #[cfg(feature = "youtube")]
            let video = self.fullscreen.video.enabled() && self.video_available();
            self.fullscreen.reset(current);
            self.fullscreen.panel = panel;
            #[cfg(feature = "youtube")]
            if video {
                return Task::batch([self.load_panel(), self.toggle_video()]);
            }
            return self.load_panel();
        }
        #[cfg(feature = "youtube")]
        if self.fullscreen.video.enabled() {
            return self.sync_video();
        }
        Task::none()
    }
}
