use super::{Library, Message};
use crate::platform::desktop::{DEFAULT_SIZE, MIN_SIZE, MINI_MIN_SIZE, MINI_SIZE};
use iced::{Event, Point, Size, Subscription, Task, event, mouse, window};
use uikit::window::{WindowChrome, frame};

#[cfg(test)]
#[path = "../../tests/app/chrome.rs"]
mod tests;

#[derive(Clone, Copy)]
pub(crate) enum Action {
    Open(window::Id, Size),
    Resized(Size),
    Maximized(Size, bool),
    Cursor(Point),
    #[cfg(target_os = "macos")]
    Grip(Point),
    Press,
    Release,
    Show,
    Minimize,
    Maximize,
    Resize,
}

pub(super) fn event(event: Event, _: event::Status, id: window::Id) -> Option<Message> {
    use mouse::{Button::Left, Event as Mouse};
    use window::Event as Win;
    let action = match event {
        Event::Window(Win::Opened { size, .. }) => Action::Open(id, size),
        Event::Window(Win::Resized(size)) => Action::Resized(size),
        Event::Window(Win::CloseRequested) => return Some(Message::Close),
        Event::Window(Win::FileDropped(path)) => {
            return Some(Message::Library(Library::Import(vec![path])));
        }
        Event::Mouse(Mouse::ButtonReleased(Left)) | Event::Window(Win::Unfocused) => {
            Action::Release
        }
        _ => return None,
    };
    Some(Message::Window(action))
}

pub(super) struct Window {
    chrome: WindowChrome,
    full_size: Size,
    pub(super) mini_layout: bool,
    restore_maximized: bool,
    pub(super) mini: bool,
}

impl Default for Window {
    fn default() -> Self {
        Self {
            chrome: WindowChrome::new()
                .framed()
                .with_min_size(frame::outer(MIN_SIZE)),
            full_size: frame::outer(DEFAULT_SIZE),
            mini_layout: false,
            restore_maximized: false,
            mini: false,
        }
    }
}

impl Window {
    pub(super) fn id(&self) -> Option<window::Id> {
        self.chrome.focused
    }

    pub(super) fn in_mini_mode(&self) -> bool {
        // The layout catches up with the requested mode on the resize event.
        self.mini || self.mini_layout
    }

    pub(super) fn maximized(&self) -> bool {
        self.id()
            .is_some_and(|id| self.chrome.maximized.contains(&id))
    }

    pub(super) fn tracking(&self) -> bool {
        self.chrome.pending_drag.is_some() || self.chrome.resize.is_some()
    }

    pub(super) fn motion(&self) -> Subscription<Message> {
        if !self.tracking() {
            return Subscription::none();
        }
        event::listen_with(|event, _, _| match event {
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                Some(Message::Window(Action::Cursor(position)))
            }
            _ => None,
        })
    }

    pub(super) fn update(&mut self, action: Action) -> Task<Message> {
        if let Action::Open(id, size) = action {
            self.chrome.on_focused(id);
            self.chrome.on_size(id, size);
            self.full_size = size;
        }
        let Some(id) = self.id() else {
            return Task::none();
        };
        match action {
            Action::Cursor(position) => return self.chrome.on_cursor_moved(position),
            #[cfg(target_os = "macos")]
            Action::Grip(local) => {
                let size = self.chrome.sizes[&id];
                let side = uikit::window::RESIZE_HANDLE_SIZE;
                self.chrome.cursor = Some(Point::new(
                    size.width - side + local.x,
                    size.height - side + local.y,
                ));
            }
            Action::Press => self.chrome.arm_drag(id),
            Action::Release => {
                self.chrome.disarm_drag();
                self.chrome.stop_resize();
            }
            Action::Show => return show(id),
            Action::Minimize => return window::minimize(id, true),
            Action::Maximize if !self.mini => return self.chrome.toggle_maximize(id),
            Action::Resize if !self.maximized() => {
                // winit does not implement native drag-resize on macOS.
                #[cfg(target_os = "macos")]
                self.chrome.start_resize(id, self.full_size);
                #[cfg(not(target_os = "macos"))]
                return window::drag_resize(id, window::Direction::SouthEast);
            }
            Action::Resized(size) => return self.resized(id, size),
            Action::Maximized(size, yes)
                if !self.mini && self.chrome.sizes.get(&id) == Some(&size) =>
            {
                if yes {
                    self.chrome.maximized.insert(id);
                } else {
                    self.chrome.maximized.remove(&id);
                    if size.width >= self.chrome.min_size.width
                        && size.height >= self.chrome.min_size.height
                    {
                        self.full_size = size;
                    }
                }
            }
            _ => {}
        }
        Task::none()
    }

    fn resized(&mut self, id: window::Id, size: Size) -> Task<Message> {
        self.chrome.on_size(id, size);
        self.sync_layout(size);
        if self.mini {
            return Task::none();
        }
        if self.chrome.resize.is_some() {
            self.full_size = size;
            return Task::none();
        }
        window::is_maximized(id).map(move |yes| Message::Window(Action::Maximized(size, yes)))
    }

    fn sync_layout(&mut self, size: Size) {
        if self.mini == self.mini_layout {
            return;
        }
        let minimum = frame::outer(MIN_SIZE);
        let compact = size.width.round() < minimum.width || size.height.round() < minimum.height;
        if compact == self.mini {
            self.mini_layout = self.mini;
        }
    }

    pub(super) fn toggle_mini(&mut self) -> Task<Message> {
        let Some(id) = self.id() else {
            return Task::none();
        };
        self.mini = !self.mini;
        self.sync_layout(self.chrome.sizes[&id]);
        self.chrome.stop_resize();
        self.chrome.disarm_drag();
        if self.mini {
            self.restore_maximized = self.chrome.maximized.remove(&id);
            self.chrome.min_size = frame::outer(MINI_MIN_SIZE);
            let restore = if self.restore_maximized {
                window::maximize(id, false)
            } else {
                Task::none()
            };
            restore
                .chain(window::set_min_size(id, Some(self.chrome.min_size)))
                .chain(window::resize(id, frame::outer(MINI_SIZE)))
                .chain(window::set_level(id, window::Level::AlwaysOnTop))
        } else {
            self.chrome.min_size = frame::outer(MIN_SIZE);
            let restore = window::set_level(id, window::Level::Normal)
                .chain(window::set_min_size(id, Some(self.chrome.min_size)))
                .chain(window::resize(id, self.full_size));
            if self.restore_maximized {
                restore.chain(self.chrome.toggle_maximize(id))
            } else {
                restore
            }
        }
    }
}

fn show(id: window::Id) -> Task<Message> {
    let restore = move || window::minimize(id, false).chain(window::gain_focus(id));
    #[cfg(target_os = "linux")]
    {
        window::is_minimized(id).then(move |state| match state {
            // Wayland leaves activation to the compositor and cannot report minimization.
            None => window::request_user_attention(id, Some(window::UserAttention::Informational)),
            Some(false) => window::gain_focus(id),
            Some(true) => restore(),
        })
    }
    #[cfg(not(target_os = "linux"))]
    restore()
}
