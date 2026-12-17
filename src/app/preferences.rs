use super::*;
use crate::i18n::Language;
use crate::storage::PixelGrid;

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
    Language(Language),
    Autostart(bool),
    Checked(Result<bool, String>),
    Retry,
    StartMini(bool),
    RestoreQueue(bool),
    RecordHistory(bool),
    ShowArtwork(bool),
    Obs(bool),
    CopyObsUrl,
    OpenObsEditor,
    PixelGrid(PixelGrid),
    SaveGrid,
    LineFocus(Option<usize>),
    PreloadNext(bool),
    AutoAdvance(bool),
    SmartQueue(bool),
    SearchArtists(bool),
    AskQuality(bool),
    ApplyBaseUrl,
    CopyPath,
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

fn open_obs_editor() -> Task<Message> {
    Task::perform(
        async {
            tokio::task::spawn_blocking(|| open::that_detached(obs::EDITOR))
                .await
                .map_err(|_| "Сбой запуска браузера")?
                .map(|()| String::new())
                .map_err(|_| "Не удалось открыть системный браузер".into())
        },
        Message::Notice,
    )
}

impl Model {
    pub(super) fn preference(&mut self, action: Action) -> Task<Message> {
        match action {
            Action::Language(language) => {
                if self.config.language != language {
                    self.config.language = language;
                    return self.save_config();
                }
            }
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
            Action::Obs(on) => return self.set_obs_enabled(on),
            Action::CopyObsUrl if self.obs.running() => {
                return uikit::clipboard::write(obs::URL.to_owned());
            }
            Action::OpenObsEditor if self.obs.running() => return open_obs_editor(),
            Action::CopyObsUrl | Action::OpenObsEditor => {}
            Action::LineFocus(index) => {
                self.line_focus = index.filter(|&i| i < self.config.pixel_grid.effects.lines.len());
            }
            Action::PixelGrid(grid) => {
                if !grid.valid() {
                    return self.error("Недопустимые параметры пиксельной сетки".into());
                }
                if self.config.pixel_grid != grid {
                    self.config.pixel_grid = grid;
                    return self.schedule_grid_save();
                }
            }
            Action::SaveGrid => return self.save_grid_when_idle(),
            Action::PreloadNext(on) => {
                self.config.preload_next = on;
                return self.prefetch();
            }
            Action::AutoAdvance(on) => {
                self.config.auto_advance = on;
                return self.prefetch();
            }
            Action::SmartQueue(on) => {
                self.config.smart_queue = on;
                self.player.queue.set_queue_loop(!on);
                return self.refresh_suggestions();
            }
            Action::SearchArtists(on) => {
                self.config.search_artists = on;
                return self.refresh_suggestions();
            }
            Action::AskQuality(on) => self.config.ask_quality = on,
            Action::ApplyBaseUrl => return self.apply_base_url(),
            Action::CopyPath => {
                return uikit::clipboard::write(self.storage.root.display().to_string());
            }
        }
        Task::none()
    }

    fn apply_base_url(&mut self) -> Task<Message> {
        let Some(Dialog::BaseUrl(id, raw)) = &self.dialog else {
            return Task::none();
        };
        let Some(provider) = self.providers.registered_service(id) else {
            return Task::none();
        };
        let Some(default) = provider.default_base_url() else {
            return Task::none();
        };
        let url = match crate::plugins::providers::validate_base_url(raw) {
            Ok(url) => url,
            Err(error) => return self.error(error),
        };
        let changed = provider.base_url().as_ref() != Some(&url);
        let address = url.origin().ascii_serialization();
        if let Err(error) = provider.set_base_url(url) {
            return self.error(error);
        }
        if address == default.trim_end_matches('/') {
            self.config.provider_urls.remove(*id);
        } else {
            self.config.provider_urls.insert((*id).into(), address);
        }
        let id = *id;
        self.dialog = None;
        self.notice = None;
        if !changed {
            return Task::none();
        }
        self.catalog.invalidate_tabs();
        Task::batch([self.refresh_audio_origin(id), self.refresh_suggestions()])
    }

    pub(super) fn set_sidebar(&mut self, id: &'static str, visible: bool) {
        if visible {
            self.config.hidden_sidebar.remove(id);
        } else {
            self.config.hidden_sidebar.insert(id.into());
        }
    }

    pub(super) fn set_provider(&mut self, id: &'static str, enabled: bool) -> Task<Message> {
        let Some(provider) = self.providers.registered_service(id) else {
            return Task::none();
        };
        if enabled {
            if self.login.pending(id) {
                return Task::none();
            }
            if provider.account().is_some_and(|a| !a.signed_in()) {
                return self.show_dialog(Some(Dialog::Account(id, String::new())));
            }
            if !self.config.disabled_providers.remove(id) {
                return Task::none();
            }
        } else {
            if self.config.disabled_providers.contains(id) {
                if let Some(account) = provider.account() {
                    account.sign_out();
                    return self.login.forget(&self.storage, id);
                }
                return Task::none();
            }
            if provider.capabilities().download
                && !self.saving.stopped
                && let Err(error) = self.manager.pause_provider(id)
            {
                return self.error(error);
            }
            self.config.disabled_providers.insert(id.into());
        }
        let forget = if !enabled && provider.account().is_some() {
            self.login.forget(&self.storage, id)
        } else {
            Task::none()
        };
        Task::batch([
            forget,
            self.save_config(),
            self.refresh_providers(id, enabled),
        ])
    }

    pub(super) fn refresh_providers(&mut self, id: &str, enabled: bool) -> Task<Message> {
        self.catalog.invalidate_tabs();
        self.providers
            .apply_disabled(&self.config.disabled_providers);
        self.providers
            .configure_filters(&self.filters, self.config.block_ads);
        if !enabled {
            if let Some(kind) = self.catalog.search_kind
                && !self
                    .providers
                    .remote()
                    .any(|p| p.capabilities().supports(kind))
            {
                self.catalog.search_kind = None;
            }
            self.reset_provider_audio(id);
        }
        let catalog = &self.catalog;
        let refresh = match (&catalog.page, &catalog.pending_page) {
            (page, pending)
                if !enabled
                    && (page.service_id() == Some(id)
                        || pending.as_ref().and_then(Page::service_id) == Some(id)) =>
            {
                self.navigate(self.start_page())
            }
            (Page::Settings | Page::Downloads | Page::Queue, None) => self.load_art(),
            _ => self.load(false),
        };
        Task::batch([refresh, self.refresh_suggestions()])
    }
}
