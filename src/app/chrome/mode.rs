use super::*;

impl Window {
    pub(in crate::app) fn in_fullscreen(&self) -> bool {
        self.fullscreen && !self.switching
    }

    pub(super) fn toggle_fullscreen(&mut self, id: window::Id) -> Task<Message> {
        self.chrome.disarm_drag();
        self.chrome.stop_resize();
        self.revision = self.revision.wrapping_add(1);
        let clear = self.clear_limit(id);
        if !self.fullscreen {
            self.fullscreen = true;
            self.measurement = None;
            return clear.chain(self.apply_fullscreen_frame(id));
        }
        let exit = window::set_mode(id, window::Mode::Windowed);
        #[cfg(target_os = "macos")]
        let exit = exit.chain(crate::platform::macos::confirm_exit(id).discard());
        let (task, handle) = exit.chain(self.check_mode(id)).abortable();
        self.measurement = Some(handle.abort_on_drop());
        clear.chain(task)
    }

    pub(super) fn apply_fullscreen_frame(&self, id: window::Id) -> Task<Message> {
        let mut task = Task::none();
        // winit clips maximized borderless windows to rcWork, even in fullscreen.
        // Keep the original maximize state until the window is restored.
        #[cfg(windows)]
        if self.chrome.maximized.contains(&id) {
            task = window::maximize(id, !self.fullscreen);
        }
        if self.fullscreen {
            // Wayland still reports Windowed until the compositor configures
            // the new size. Let the resulting window events confirm the mode.
            task = task.chain(window::set_mode(id, window::Mode::Fullscreen));
        }
        #[cfg(windows)]
        let task = task.chain(crate::platform::desktop::set_corners(id, self.fullscreen).discard());
        task
    }

    // Keep desktop placement suspended until the system has restored the window.
    // Resize and focus events also cover exits initiated outside the application.
    pub(super) fn check_mode(&self, id: window::Id) -> Task<Message> {
        let revision = self.revision;
        #[cfg(target_os = "macos")]
        let restored = crate::platform::macos::windowed(id);
        #[cfg(not(target_os = "macos"))]
        let restored = window::mode(id).map(|mode| mode == window::Mode::Windowed);
        restored.then(move |restored| {
            if restored {
                Task::done(Message::Window(Action::Windowed(revision)))
            } else {
                Task::none()
            }
        })
    }

    pub(super) fn sync_layout(&mut self, size: Size) {
        if self.mini == self.mini_layout {
            return;
        }
        let minimum = self.minimum(false);
        let compact = size.width.round() < minimum.width || size.height.round() < minimum.height;
        if compact == self.mini || (self.mini && size == self.fit(frame::outer(MINI_SIZE))) {
            self.mini_layout = self.mini;
        }
    }

    pub(in crate::app) fn toggle_mini(&mut self) -> Task<Message> {
        let Some(id) = self.id() else {
            return Task::none();
        };
        self.mini = !self.mini;
        self.chrome.stop_resize();
        self.chrome.disarm_drag();
        if self.mini {
            self.panels = Panels::default();
            self.restore_maximized = self.chrome.maximized.remove(&id);
            self.restore_fullscreen = self.fullscreen;
        } else {
            self.panels.cancel();
            if self.restore_maximized {
                self.chrome.maximized.insert(id);
            }
        }
        self.chrome.min_size = self.minimum(self.mini);
        self.sync_layout(self.chrome.sizes[&id]);
        self.switching = true;
        if self.fullscreen {
            return self.toggle_fullscreen(id);
        }
        #[cfg(target_os = "macos")]
        if !self.mini {
            return crate::platform::macos::pin_surface(id, None)
                .discard()
                .chain(self.measure(id, false));
        }
        self.measure(id, false)
    }
}
