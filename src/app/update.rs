use super::*;
use crate::platform::{self, MediaKey};
use iced::keyboard::{Event, Key, key::Named};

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
        Key::Named(Named::Escape) => Some(Message::Dialog(None)),
        Key::Named(Named::Space) => Some(Message::Player(Player::Key(MediaKey::Toggle))),
        Key::Named(Named::ArrowRight) if modifiers.command() => {
            Some(Message::Player(Player::Key(MediaKey::Next)))
        }
        Key::Named(Named::ArrowLeft) if modifiers.command() => {
            Some(Message::Player(Player::Key(MediaKey::Previous)))
        }
        Key::Character("o") if modifiers.command() => Some(Message::Library(Library::Pick)),
        Key::Character("m") if modifiers.command() => Some(Message::Mini),
        _ => None,
    }
}

impl App {
    pub(super) fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Boot(result) => match result.and_then(Bootstrap::start) {
                Ok((model, tasks)) => {
                    self.model = Some(Box::new(model));
                    tasks
                }
                Err(error) => {
                    self.failure = Some(error);
                    Task::none()
                }
            },
            Message::Retry => {
                self.failure = None;
                bootstrap::load()
            }
            Message::Close if self.model.is_none() => iced::exit(),
            _ => match &mut self.model {
                Some(model) => model.update(message),
                None => Task::none(),
            },
        }
    }
}

impl Model {
    pub(super) fn notify(&mut self, result: Result<String, String>) {
        match result {
            Ok(text) if text.is_empty() => {}
            Ok(text) => self.notice = Some((false, text)),
            Err(error) => {
                eprintln!(r#"{{"event":"operation_failed"}}"#);
                self.notice = Some((true, error));
            }
        }
    }

    pub(super) fn error(&mut self, error: String) -> Task<Message> {
        self.notify(Err(error));
        Task::none()
    }

    pub(super) fn update(&mut self, message: Message) -> Task<Message> {
        use Message as M;
        if self.saving.closing
            && !matches!(
                message,
                M::Exit(_) | M::Saved(_) | M::Download(_) | M::Imported(_) | M::Attached(_)
            )
        {
            return Task::none();
        }
        match message {
            M::Navigate(page) => return self.navigate(page),
            M::Find => {
                let query = self.catalog.query.trim();
                if query.is_empty() {
                    return self.navigate(Page::Library);
                }
                return self.navigate(Page::Search(query.to_owned()));
            }
            M::More if self.catalog.more && self.catalog.request.is_none() => {
                return self.load(true);
            }
            M::Scroll(first, visible) => {
                if (first, visible) != (self.catalog.first, self.catalog.visible) {
                    self.catalog.first = first;
                    self.catalog.visible = visible.clamp(1, 96);
                    return self.load_art();
                }
            }
            M::Loaded(ticket, result) => return self.loaded(ticket, result),
            M::Remote(ticket, result) => return self.remote_loaded(ticket, result),
            M::Art(name, image) => {
                self.artwork.insert(name, image);
                if self.artwork.idle() {
                    return self.load_art();
                }
            }
            M::Library(action) => return self.library_action(action),
            M::Attached(result) => {
                self.importing = self.importing.saturating_sub(1);
                let task = match result {
                    Ok(Some(track)) => {
                        self.notify(Ok("Локальная копия подключена".into()));
                        self.changed(*track)
                    }
                    Ok(None) => Task::none(),
                    Err(error) => self.error(error),
                };
                return if self.saving.closing {
                    self.finish()
                } else {
                    task
                };
            }
            M::Imported(result) => {
                self.importing = self.importing.saturating_sub(1);
                self.notify(result);
                if self.saving.closing {
                    return self.finish();
                }
                return self.navigate(Page::Library);
            }
            M::Updated(result) => {
                self.notify(result);
                return self.load(false);
            }
            M::Changed(Ok(track)) => return self.changed(*track),
            M::Removed(id, Ok(())) => return self.removed(id),
            M::Removed(_, Err(e)) | M::Changed(Err(e)) => self.notify(Err(e)),
            M::Player(action) => return self.player_action(action),
            M::Resolved(ticket, result) => return self.resolved(ticket, result),
            M::Audio(event) => return self.audio(event),
            M::Transfer(action) => return self.transfer(action),
            M::Download(event) => return self.download_event(*event),
            M::Notice(result) => self.notify(result),
            M::Dismiss => self.notice = None,
            M::Details(index) => {
                if let Some(track) = self.rows().get(index).cloned() {
                    self.notice = None;
                    self.dialog = Some(Dialog::Details(Box::new(track)));
                }
            }
            M::Dialog(dialog) => {
                if matches!(dialog, Some(Dialog::CopyPlaylist | Dialog::Playlist)) {
                    self.playlist_name.clear();
                }
                self.notice = None;
                self.dialog = dialog;
            }
            M::Input(field, text) => self.input(field, text),
            M::Saved(result) => return self.saved(result),
            M::Close => return self.close(false),
            M::Exit(Ok(())) => return iced::exit(),
            M::Exit(Err(error)) => {
                self.saving.closing = false;
                self.notify(Err(error));
            }
            other => return self.settings(other),
        }
        Task::none()
    }

    fn input(&mut self, field: Field, text: String) {
        if text.len() > 4096 {
            self.notify(Err("Слишком длинное значение".into()));
            return;
        }
        match field {
            Field::Search => self.catalog.query = text,
            Field::Playlist => self.playlist_name = text,
            Field::Link => self.link = text,
            _ => {
                if let Some(Dialog::Details(track)) = &mut self.dialog {
                    match field {
                        Field::Title => track.title = text,
                        Field::Artist => track.artist = text,
                        Field::Album => track.album = text,
                        _ => {}
                    }
                }
            }
        }
    }

    fn settings(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Block(enabled) => {
                self.config.block_ads = enabled;
                for provider in self.providers.iter().filter(|p| p.capabilities().filtering) {
                    self.blocker.set_enabled(provider.id(), enabled);
                }
            }
            Message::RefreshRules => {
                let blocker = self.blocker.clone();
                return Task::perform(
                    async move {
                        blocker
                            .force_refresh()
                            .await
                            .map(|_| "Правила фильтрации актуальны".into())
                    },
                    Message::Notice,
                );
            }
            Message::Limit(n) => match self.manager.set_limit(n) {
                Ok(()) => self.config.download_limit = n,
                Err(error) => self.notify(Err(error)),
            },
            Message::Handle(handle) => match MediaSession::attach(handle) {
                Ok((session, stream)) => {
                    self.player.media = Some(session);
                    return Task::run(stream, |key| Message::Player(Player::Key(key)));
                }
                Err(error) => self.notify(Err(error)),
            },
            Message::Window(id) => {
                self.window = Some(id);
                return Task::batch([
                    platform::window_handle(id).map(Message::Handle),
                    window::set_min_size(id, Some(Size::new(900.0, 570.0))),
                ]);
            }
            Message::Resize(size) if !self.mini && size.width >= 900.0 => {
                self.full_size = size;
                self.catalog.visible = (size.height / 60.0).ceil() as usize;
                return self.load_art();
            }
            Message::Mini => return self.toggle_mini(),
            _ => {}
        }
        Task::none()
    }

    fn toggle_mini(&mut self) -> Task<Message> {
        let Some(id) = self.window else {
            return Task::none();
        };
        self.mini = !self.mini;
        let (min, size, level) = if self.mini {
            (
                Size::new(470.0, 138.0),
                Size::new(540.0, 154.0),
                window::Level::AlwaysOnTop,
            )
        } else {
            (
                Size::new(900.0, 570.0),
                self.full_size,
                window::Level::Normal,
            )
        };
        window::set_min_size(id, Some(min))
            .chain(window::resize(id, size))
            .chain(window::set_level(id, level))
    }
}
