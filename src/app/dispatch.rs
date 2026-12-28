use super::*;
use crate::platform::MediaKey;
use uikit::keyboard::{Event, Key, key::Named};

pub(super) fn shortcut(event: Event) -> Option<Message> {
    let Event::KeyPressed {
        key,
        modifiers,
        repeat: false,
        ..
    } = event
    else {
        return None;
    };
    match key.as_ref() {
        Key::Named(Named::Escape) => Some(Message::Escape),
        Key::Named(Named::F11) => Some(Message::Fullscreen),
        Key::Character("m") if modifiers.is_empty() => Some(Message::Player(Player::Mute)),
        Key::Named(Named::Space) => Some(Message::Player(Player::Key(MediaKey::Toggle))),
        Key::Named(Named::ArrowRight) if modifiers.command() => {
            Some(Message::Player(Player::Key(MediaKey::Next)))
        }
        Key::Named(Named::ArrowLeft) if modifiers.command() => {
            Some(Message::Player(Player::Key(MediaKey::Previous)))
        }
        Key::Character("o") if modifiers.command() => Some(Message::Library(Library::Pick)),
        Key::Character("e") if modifiers.command() => {
            Some(Message::Equalizer(equalizer::Action::Toggle))
        }
        Key::Character("m") if modifiers.command() => Some(Message::Mini),
        Key::Character("t") if modifiers.command() => Some(Message::NextTheme),
        _ => None,
    }
}

impl App {
    pub(super) fn update(&mut self, message: Message) -> Task<Message> {
        if matches!(message, Message::ReadLyrics(_)) {
            return self
                .model
                .as_mut()
                .map_or_else(Task::none, |model| model.update(message));
        }
        let was_visible = self.mini_visible();
        let sync_tray = matches!(
            message,
            Message::Boot(_)
                | Message::Window(chrome::Action::Open(..))
                | Message::Preference(preferences::Action::Language(_))
        );
        let task = self.dispatch(message);
        if sync_tray {
            self.sync_tray();
        }
        let visible = self.mini_visible();
        let Some(model) = &mut self.model else {
            return task;
        };
        model.sync_obs();
        let task = match model.sync_lyrics(&mut self.window) {
            Some(lyrics) => Task::batch([task, lyrics]),
            None => task,
        };
        if visible {
            return Task::batch([task, model.sync_mini(!was_visible)]);
        }
        if was_visible {
            model.mini.hide();
        }
        task
    }

    fn mini_visible(&self) -> bool {
        self.window.mini_layout
            && self
                .model
                .as_ref()
                .is_some_and(|model| !model.saving.closing)
    }

    fn dispatch(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Boot(result) => self.boot(result),
            Message::Retry => {
                self.failure = None;
                bootstrap::load()
            }
            Message::Window(action) => self.window_action(action),
            #[cfg(windows)]
            Message::TaskbarTheme(light) => {
                if let Some(tray) = &self.tray
                    && tray.refresh(light).is_err()
                {
                    eprintln!(r#"{{"event":"tray_update_failed"}}"#);
                }
                Task::none()
            }
            Message::Mini
                if self
                    .model
                    .as_ref()
                    .is_some_and(|m| !m.saving.closing && !m.fullscreen.open()) =>
            {
                if self.window.mini
                    && let Some(model) = &mut self.model
                {
                    model.equalizer_focus = None;
                }
                self.window.toggle_mini()
            }
            Message::Fullscreen
            | Message::Screen(_)
            | Message::ToggleLyrics
            | Message::Navigate(Page::Queue)
                if self.window.in_mini_mode() =>
            {
                Task::none()
            }
            Message::Escape if self.window.in_fullscreen() && self.unobstructed() => {
                self.window.update(chrome::Action::ToggleFullscreen)
            }
            Message::NextTheme => self.appearance.next(),
            Message::ThemeSaved(saved, ok) => self.theme_saved(saved, ok),
            Message::Close if self.model.is_none() => self.appearance.exit(),
            Message::Exit(Ok(())) => {
                if let Some(model) = &mut self.model
                    && matches!(model.updates, updates::State::Restarting)
                {
                    return model.restart();
                }
                self.appearance.exit()
            }
            Message::Restarted(Ok(child)) => {
                if let Some(model) = &mut self.model {
                    model.saving.child = Some(child);
                }
                self.appearance.exit()
            }
            _ => self.forward(message),
        }
    }

    fn boot(
        &mut self,
        result: Result<std::sync::Arc<Bootstrap>, (crate::i18n::Language, String)>,
    ) -> Task<Message> {
        match result.and_then(Bootstrap::start) {
            Ok((mut model, tasks)) => {
                let tasks = Task::batch([tasks, model.startup_check()]);
                let mini = model.config.start_mini;
                self.model = Some(Box::new(model));
                if mini && !self.window.mini {
                    Task::batch([tasks, self.window.toggle_mini()])
                } else {
                    tasks
                }
            }
            Err(error) => {
                self.failure = Some(error);
                Task::none()
            }
        }
    }

    fn window_action(&mut self, action: chrome::Action) -> Task<Message> {
        let was_mini = self.window.mini_layout;
        let task = self.window.update(action);
        if was_mini
            && !self.window.mini_layout
            && let Some(model) = &self.model
        {
            return Task::batch([task, model.scroll_catalog()]);
        }
        if matches!(action, chrome::Action::Open(..))
            && !self.window.mini
            && self.model.as_ref().is_some_and(|m| m.config.start_mini)
        {
            Task::batch([task, self.window.toggle_mini()])
        } else {
            task
        }
    }

    fn unobstructed(&self) -> bool {
        self.model.as_ref().is_none_or(|model| {
            !model.fullscreen.open()
                && !model.catalog.lyrics_open
                && model.equalizer_focus.is_none()
                && model.dialog.is_none()
                && model.notice.is_none()
        })
    }

    fn forward(&mut self, message: Message) -> Task<Message> {
        let Some(model) = &mut self.model else {
            return Task::none();
        };
        let task = if self.window.mini_layout && !model.saving.closing {
            model.mini_update(&mut self.window, message)
        } else {
            model.update(message)
        };
        if model.fullscreen.open() {
            Task::batch([task, model.sync_screen()])
        } else {
            task
        }
    }
}
