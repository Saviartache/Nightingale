use super::*;

#[cfg(test)]
#[path = "../../tests/app/preferences.rs"]
mod tests;

#[derive(Default)]
pub(super) enum State {
    #[default]
    Checking,
    Ready(bool),
    Updating(bool),
    Unavailable(String),
}

#[derive(Clone)]
pub enum Action {
    Autostart(bool),
    Checked(Result<bool, String>),
    Retry,
    StartMini(bool),
    RestoreQueue(bool),
    RecordHistory(bool),
    ShowArtwork(bool),
    PreloadNext(bool),
    AutoAdvance(bool),
    AskQuality(bool),
    CopyPath,
    #[cfg(feature = "youtube")]
    YouTubePlayer(bool),
    #[cfg(feature = "youtube")]
    AutoFfmpeg(bool),
}

pub(super) fn check_autostart() -> Task<Message> {
    autostart(None)
}

fn autostart(desired: Option<bool>) -> Task<Message> {
    Task::perform(
        async move {
            tokio::task::spawn_blocking(move || crate::platform::autostart::configure(desired))
                .await
                .map_err(|_| "Не удалось проверить автозапуск".to_owned())?
                .map_err(|error| format!("Автозапуск недоступен · {error}"))
        },
        |result| Message::Preference(Action::Checked(result)),
    )
}

impl Model {
    pub(super) fn preference(&mut self, action: Action) -> Task<Message> {
        match action {
            Action::Autostart(enable) => {
                if matches!(self.preferences, State::Ready(current) if current != enable) {
                    self.preferences = State::Updating(enable);
                    return autostart(Some(enable));
                }
            }
            Action::Checked(result) => {
                self.preferences = match result {
                    Ok(value) => State::Ready(value),
                    Err(error) => State::Unavailable(error),
                };
            }
            Action::Retry => {
                if matches!(self.preferences, State::Unavailable(_)) {
                    self.preferences = State::Checking;
                    return check_autostart();
                }
            }
            Action::StartMini(on) => self.config.start_mini = on,
            Action::RestoreQueue(on) => {
                self.config.restore_queue = on;
                return self.save(true);
            }
            Action::RecordHistory(on) => self.config.record_history = on,
            Action::ShowArtwork(on) => {
                self.config.show_artwork = on;
                if on {
                    return self.load_art();
                }
                self.artwork.clear();
            }
            Action::PreloadNext(on) => {
                self.config.preload_next = on;
                return self.prefetch();
            }
            Action::AutoAdvance(on) => {
                self.config.auto_advance = on;
                return self.prefetch();
            }
            Action::AskQuality(on) => self.config.ask_quality = on,
            Action::CopyPath => {
                return iced::clipboard::write(self.storage.root.display().to_string());
            }
            #[cfg(feature = "youtube")]
            Action::YouTubePlayer(on) => self.config.youtube_player = on,
            #[cfg(feature = "youtube")]
            Action::AutoFfmpeg(on) => self.config.auto_ffmpeg = on,
        }
        Task::none()
    }

    pub(super) fn set_sidebar(&mut self, id: &'static str, visible: bool) {
        if visible {
            self.config.hidden_sidebar.remove(id);
        } else {
            self.config.hidden_sidebar.insert(id.into());
        }
    }

    pub(super) fn set_provider(&mut self, id: &'static str, enabled: bool) -> Task<Message> {
        if !self.providers.registered_remote().any(|p| p.id() == id)
            || self.providers.find(id).is_some() == enabled
        {
            return Task::none();
        }
        if enabled {
            self.config.disabled_providers.remove(id);
        } else {
            if !self.saving.stopped
                && let Err(error) = self.manager.pause_provider(id)
            {
                return self.error(error);
            }
            self.config.disabled_providers.insert(id.into());
        }
        self.providers
            .apply_disabled(&self.config.disabled_providers);
        self.providers
            .configure_filters(&self.filters, self.config.block_ads);
        if !enabled {
            let current = self.player.queue.current();
            if current.is_some_and(|t| t.provider == id)
                && (self.player.starting() || self.player.active && self.player.streaming)
            {
                self.stop();
            }
            self.clear_audio_cache();
        }
        let refresh = match self.catalog.page {
            Page::Service(provider)
            | Page::AccountLikes(provider)
            | Page::AccountLists(provider)
            | Page::PublicPlaylist(provider, _)
                if provider == id && !enabled =>
            {
                self.navigate(self.start_page())
            }
            Page::Settings | Page::Downloads | Page::Queue => self.load_art(),
            _ => self.load(false),
        };
        let account = if enabled
            && self
                .providers
                .find(id)
                .is_some_and(|provider| provider.capabilities().account)
        {
            self.restore_account()
        } else {
            Task::none()
        };
        Task::batch([refresh, self.prefetch(), account])
    }
}
