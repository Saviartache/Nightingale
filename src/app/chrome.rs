use super::{Library, Message};
use crate::platform::desktop::{DEFAULT_SIZE, MIN_SIZE, MINI_MIN_SIZE, MINI_SIZE};
use iced::{Event, Point, Rectangle, Size, Subscription, Task, event, mouse, window};
use uikit::window::{WindowChrome, frame};

mod panels;
mod placement;
pub(super) use panels::Panels;

#[cfg(test)]
#[path = "../../tests/app/chrome.rs"]
mod tests;

#[derive(Clone, Copy)]
pub(crate) enum Action {
    Open(window::Id, Size),
    Moved(Point),
    Refresh,
    Measured(u64, Option<Point>, Option<Rectangle>),
    Resized(Size),
    PanelFrame(iced::time::Instant),
    Maximized(Size, bool),
    Cursor(Point),
    #[cfg(target_os = "macos")]
    Grip(Point),
    Press,
    Release,
    Unfocused,
    Alt(bool),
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
        Event::Window(Win::Moved(position)) => Action::Moved(position),
        Event::Window(Win::Rescaled(_) | Win::Focused) => Action::Refresh,
        Event::Window(Win::Resized(size)) => Action::Resized(size),
        Event::Window(Win::CloseRequested) => return Some(Message::Close),
        Event::Window(Win::FileDropped(path)) => {
            return Some(Message::Library(Library::Import(vec![path])));
        }
        Event::Mouse(Mouse::ButtonReleased(Left)) => Action::Release,
        Event::Window(Win::Unfocused) => Action::Unfocused,
        Event::Keyboard(iced::keyboard::Event::ModifiersChanged(keys)) => Action::Alt(keys.alt()),
        _ => return None,
    };
    Some(Message::Window(action))
}

pub(super) struct Window {
    chrome: WindowChrome,
    full_size: Size,
    full_offset: Option<iced::Vector>,
    position: Option<Point>,
    area: Option<Rectangle>,
    revision: u64,
    measurement: Option<iced::task::Handle>,
    switching: bool,
    grip_limit: Option<Size>,
    pub(super) alt_pressed: bool,
    pub(super) mini_layout: bool,
    pub(super) panels: Panels,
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
            full_offset: None,
            position: None,
            area: None,
            revision: 0,
            measurement: None,
            switching: false,
            grip_limit: None,
            alt_pressed: false,
            mini_layout: false,
            panels: Panels::default(),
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
        if self.panels.animating() {
            return window::frames().map(|now| Message::Window(Action::PanelFrame(now)));
        }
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
            return self.measure(id, false);
        }
        let Some(id) = self.id() else {
            return Task::none();
        };
        match action {
            Action::PanelFrame(now) => return self.panel_frame(id, now),
            Action::Moved(position) if self.position != Some(position) => {
                self.position = Some(position);
                return self.measure(id, !self.switching);
            }
            Action::Refresh => return self.measure(id, false),
            Action::Measured(revision, position, area) if revision == self.revision => {
                self.measurement = None;
                return self.place(id, position, area);
            }
            Action::Cursor(position) => {
                return self.chrome.on_cursor_moved(self.limit_cursor(position));
            }
            #[cfg(target_os = "macos")]
            Action::Grip(local) => {
                let size = self.chrome.sizes[&id];
                let side = uikit::window::RESIZE_HANDLE_SIZE;
                self.chrome.cursor = Some(Point::new(
                    size.width - side + local.x,
                    size.height - side + local.y,
                ));
            }
            Action::Press | Action::Resize if self.panels.animating() => return Task::none(),
            Action::Press if self.mini_layout => {
                self.chrome.pending_drag =
                    self.chrome.cursor.map(|origin| uikit::window::PendingDrag {
                        window_id: id,
                        origin,
                    });
            }
            Action::Press => self.chrome.arm_drag(id),
            Action::Alt(pressed) => self.alt_pressed = pressed,
            Action::Release | Action::Unfocused => {
                if matches!(action, Action::Unfocused) {
                    self.alt_pressed = false;
                }
                self.chrome.disarm_drag();
                if self.chrome.resize.take().is_some() {
                    return self.apply_size(id, self.chrome.sizes[&id], false);
                }
                return self.clear_limit(id);
            }
            Action::Show => return show(id).chain(self.measure(id, false)),
            Action::Minimize => return window::minimize(id, true),
            Action::Maximize if !self.mini && !self.switching => {
                return self.clear_limit(id).chain(self.chrome.toggle_maximize(id));
            }
            Action::Resize if self.mini && self.panels.super_mini() => return Task::none(),
            Action::Resize if !self.maximized() && !self.switching => {
                self.panels.cancel();
                return self.resize_grip(id);
            }
            Action::Resized(size) => return self.resized(id, size),
            Action::Maximized(size, yes)
                if !self.mini && !self.switching && self.chrome.sizes.get(&id) == Some(&size) =>
            {
                return self.record_size(id, size, yes);
            }
            _ => {}
        }
        Task::none()
    }

    fn resized(&mut self, id: window::Id, size: Size) -> Task<Message> {
        if size.width <= 0.0 || size.height <= 0.0 {
            return Task::none();
        }
        self.confirm_panel_size(id, size);
        self.chrome.on_size(id, size);
        self.sync_layout(size);
        if self.switching {
            return Task::none();
        }
        if self.chrome.resize.is_some() {
            if !self.mini {
                self.full_size = size;
            }
            return Task::none();
        }
        if self.mini {
            return if self.outside(size) {
                self.measure(id, false)
            } else {
                Task::none()
            };
        }
        if !cfg!(target_os = "macos") {
            return window::is_maximized(id)
                .map(move |yes| Message::Window(Action::Maximized(size, yes)));
        }
        // On borderless macOS windows winit temporarily adds a title bar to
        // query is_maximized. Changing the style mask interrupts live resize.
        let zoomed = self.area.map_or_else(
            || self.maximized(),
            |area| {
                (size.width - area.width).abs() <= 1.0 && (size.height - area.height).abs() <= 1.0
            },
        );
        self.record_size(id, size, zoomed)
    }

    fn record_size(&mut self, id: window::Id, size: Size, maximized: bool) -> Task<Message> {
        if maximized {
            self.chrome.maximized.insert(id);
            return Task::none();
        }
        self.chrome.maximized.remove(&id);
        if self.outside(size) {
            return self.measure(id, false);
        }
        if size.width >= self.chrome.min_size.width && size.height >= self.chrome.min_size.height {
            self.full_size = size;
        }
        Task::none()
    }

    fn sync_layout(&mut self, size: Size) {
        if self.mini == self.mini_layout {
            return;
        }
        let minimum = self.minimum(false);
        let compact = size.width.round() < minimum.width || size.height.round() < minimum.height;
        if compact == self.mini || (self.mini && size == self.fit(frame::outer(MINI_SIZE))) {
            self.mini_layout = self.mini;
        }
    }

    pub(super) fn toggle_mini(&mut self) -> Task<Message> {
        let Some(id) = self.id() else {
            return Task::none();
        };
        self.mini = !self.mini;
        if self.mini {
            self.panels = Panels::default();
        } else {
            self.panels.cancel();
        }
        self.chrome.stop_resize();
        self.chrome.disarm_drag();
        if self.mini {
            self.restore_maximized = self.chrome.maximized.remove(&id);
        } else if self.restore_maximized {
            self.chrome.maximized.insert(id);
        }
        self.chrome.min_size = self.minimum(self.mini);
        self.sync_layout(self.chrome.sizes[&id]);
        self.switching = true;
        #[cfg(target_os = "macos")]
        if !self.mini {
            return crate::platform::macos::pin_surface(id, None)
                .discard()
                .chain(self.measure(id, false));
        }
        self.measure(id, false)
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
