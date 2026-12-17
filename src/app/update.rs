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
            Message::Boot(result) => match result.and_then(Bootstrap::start) {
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
            },
            Message::Retry => {
                self.failure = None;
                bootstrap::load()
            }
            Message::Window(action) => {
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
            Message::Escape
                if self.window.in_fullscreen()
                    && self.model.as_ref().is_none_or(|model| {
                        !model.fullscreen.open()
                            && !model.catalog.lyrics_open
                            && model.equalizer_focus.is_none()
                            && model.dialog.is_none()
                            && model.notice.is_none()
                    }) =>
            {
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
            _ => match &mut self.model {
                Some(model) => {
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
                None => Task::none(),
            },
        }
    }
}

impl Model {
    pub(super) fn update(&mut self, message: Message) -> Task<Message> {
        use Message as M;
        if self.saving.closing
            && !matches!(
                message,
                M::Exit(_)
                    | M::Restarted(_)
                    | M::Obs(_)
                    | M::Saved(_)
                    | M::ConfigSaved(_)
                    | M::Download(_)
                    | M::Imported(_)
                    | M::MiniImported(_)
                    | M::Attached(_)
                    | M::Removed(..)
            )
        {
            return Task::none();
        }
        match message {
            M::Equalizer(action) => {
                let task = self.equalizer(action);
                if self.equalizer_focus.is_some() {
                    self.fullscreen.effects_open = false;
                }
                return task;
            }
            M::Escape if self.equalizer_focus.is_some() => {
                return self.equalizer(equalizer::Action::Toggle);
            }
            M::Escape if self.fullscreen.effects_open => {
                return self.screen_action(fullscreen::Action::ToggleEffects);
            }
            M::Fullscreen => return self.toggle_fullscreen(),
            M::Escape | M::Mini if self.fullscreen.open() => return self.toggle_fullscreen(),
            M::Escape
                if self.catalog.lyrics_open && self.dialog.is_none() && self.notice.is_none() =>
            {
                return self.toggle_lyrics();
            }
            M::ToggleLyrics => return self.toggle_lyrics(),
            M::RetryLyrics => self.lyrics.reset(),
            M::OpenLyrics => return self.lyrics.open(),
            M::ReadLyrics(action) => self.read_lyrics(action),
            M::LyricsLoaded(ticket, result) => self.lyrics.loaded(ticket, result),
            M::LyricsTiming(ticket, duration, times) => self.lyrics.timed(ticket, duration, times),
            M::Navigate(tab @ (Page::Home | Page::Service(_))) => return self.find(Some(tab)),
            M::Navigate(page) => return self.select_page(page),
            M::Back => {
                if let Some(parent) = self.catalog.parents.last() {
                    return self.select_page(parent.clone());
                }
            }
            M::Refresh => return self.select_page(self.catalog.page.clone()),
            M::Filter(action) => return self.filter_playlist(action),
            M::ShowLoading(ticket) => return self.show_loading(ticket),
            M::Find => return self.find(None),
            M::FindArtist(name) => return self.find_artist(name),
            M::SearchKind(kind) => return self.set_search_kind(kind),
            M::ShowTracks(show) => {
                self.catalog.show_tracks = show;
                self.catalog.first = 0;
                return Task::batch([self.scroll_catalog(), self.load_art()]);
            }
            M::More if self.catalog.more && self.catalog.request.is_none() => {
                return self.load(true);
            }
            M::MoreRemote(ticket, page) => return self.more_remote(ticket, page),
            M::Scroll(first, visible) => {
                let visible = visible.clamp(1, 96);
                if (first, visible) != (self.catalog.first, self.catalog.visible) {
                    self.catalog.first = first;
                    self.catalog.visible = visible;
                    return self.load_art();
                }
            }
            M::Loaded(ticket, result) => return self.loaded(ticket, result),
            M::HomeLoaded(ticket, result) => return self.home_loaded(ticket, result),
            M::Remote(ticket, offset, id, result) => {
                return self.remote_loaded(ticket, offset, id, result);
            }
            M::HistoryChanged(Ok(())) if self.catalog.page == Page::History => {
                return self.load(false);
            }
            M::HistoryChanged(Err(error)) => self.notify(Err(error)),
            M::Art(event) => return self.artwork_loaded(event),
            M::Obs(event) => return self.obs_event(event),
            M::Screen(action) => return self.screen_action(action),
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
                self.catalog.invalidate_tabs();
                self.importing = self.importing.saturating_sub(1);
                self.notify(result);
                if self.saving.closing {
                    return self.finish();
                }
                return self.navigate(Page::AllTracks);
            }
            M::MiniImported(result) => return self.mini_imported(result),
            M::Updated(result) => {
                self.catalog.invalidate_tabs();
                self.notify(result);
                return self.load(false);
            }
            M::PlaylistAdded(id, result) => {
                self.catalog.invalidate_tabs();
                self.notify(result);
                if matches!(
                    self.catalog.page,
                    Page::Favorites | Page::Smart(..) | Page::AllTracks
                ) || matches!(self.catalog.page, Page::Playlist(open, _) if open == id)
                {
                    return self.load(false);
                }
            }
            M::Changed(Ok(track)) => return self.changed(*track),
            M::Removed(id, result) => return self.removed(id, result),
            M::Changed(Err(e)) => self.notify(Err(e)),
            M::Player(action) => return self.player_action(action),
            M::Resolved(ticket, result) => return self.resolved(ticket, result),
            M::Prepared(ticket, result) => return self.prepared(ticket, result),
            M::Suggested(ticket, result) => return self.suggested(ticket, result),
            M::Buffered(ticket, success) => self.buffered(ticket, success),
            M::Audio(revision, event) => return self.audio(revision, event),
            M::Transfer(action) => return self.transfer(action),
            M::Download(event) => return self.download_event(*event),
            M::Notice(result) => self.notify(result),
            M::ExpireError(started) => self.expire_error(started),
            M::Dismiss => self.notice = None,
            M::Details(index) => {
                if let Some(track) = self.rows().get(index).cloned() {
                    self.notice = None;
                    self.dialog = Some(Dialog::Details(Box::new(track)));
                }
            }
            M::Escape => {
                self.notice = None;
                self.dialog = None;
            }
            M::Dialog(dialog) => return self.show_dialog(dialog),
            M::Input(field, text) => self.input(field, text),
            M::Saved(result) => return self.saved(result),
            M::ConfigSaved(result) => return self.config_saved(result),
            M::Close => return self.close(false),
            M::Updates(action) => return self.update_release(action),
            M::Restarted(Err(error)) => return self.restart_failed(error),
            M::Exit(Err(error)) if matches!(self.updates, updates::State::Restarting) => {
                let task = self.restart_failed(crate::updater::Error::Write);
                self.notify(Err(error));
                return task;
            }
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
            Field::Token => {
                if let Some(Dialog::Account(_, token)) = &mut self.dialog {
                    *token = text;
                }
            }
            Field::Search => self.catalog.query = text,
            Field::Playlist => self.playlist_name = text,
            Field::Link => self.link = text,
            Field::BaseUrl => {
                if let Some(Dialog::BaseUrl(_, url)) = &mut self.dialog {
                    *url = text;
                }
            }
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
            Message::Preference(action) => return self.preference(action),
            Message::Account(action) => return self.account(action),
            Message::Provider(id, enabled) => return self.set_provider(id, enabled),
            Message::Sidebar(id, visible) => self.set_sidebar(id, visible),
            Message::ResetSidebar => self.config.hidden_sidebar.clear(),
            Message::ToggleServices => {
                self.catalog.services_expanded = !self.catalog.services_expanded;
            }
            Message::MoveService(from, to) => self.move_service(from, to),
            Message::ResetServiceOrder => self.config.service_order.clear(),
            Message::Block(enabled) if self.config.block_ads != enabled => {
                self.config.block_ads = enabled;
                self.providers.configure_filters(&self.filters, enabled);
                self.clear_audio_cache();
                return Task::batch([self.save_config(), self.prefetch()]);
            }
            Message::RefreshRules => {
                let filters = self.filters.clone();
                return Task::perform(
                    async move {
                        filters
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
                    if self.player.active {
                        self.publish();
                    }
                    return Task::run(stream, |key| Message::Player(Player::Key(key)));
                }
                Err(error) => self.notify(Err(error)),
            },
            _ => {}
        }
        Task::none()
    }
}
