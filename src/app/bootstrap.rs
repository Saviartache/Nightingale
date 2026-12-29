use super::*;
use crate::core::engine::{Control, PlaybackEngine};
use crate::core::queue::Repeat;
use crate::database::SavedPlayback;
use crate::i18n::Language;
use crate::plugins;
use std::sync::Arc;

#[cfg(test)]
#[path = "../../tests/app/bootstrap.rs"]
mod tests;

pub struct Bootstrap {
    storage: Storage,
    config: Config,
    db: Database,
    client: reqwest::Client,
    session: SavedPlayback,
    accounts: Result<Vec<String>, String>,
}

pub(super) fn load() -> Task<Message> {
    Task::perform(
        async {
            let boot = tokio::task::spawn_blocking(|| {
                #[cfg(windows)]
                crate::updater::cleanup();
                let storage = Storage::open().map_err(|e| (Language::default(), e))?;
                Bootstrap::isolated(storage)
            })
            .await
            .map_err(|e| (Language::default(), e.to_string()))??;
            let lang = boot.config.language;
            boot.restore().await.map_err(|e| (lang, e))
        },
        Message::Boot,
    )
}

impl Bootstrap {
    pub(super) fn isolated(storage: Storage) -> Result<Self, (Language, String)> {
        let config = storage.config().map_err(|e| (Language::default(), e))?;
        let language = config.language;
        Ok(Self {
            config,
            db: Database::open(&storage).map_err(|e| (language, e))?,
            client: crate::network::client().map_err(|e| (language, e))?,
            accounts: crate::storage::accounts::available(&storage),
            storage,
            session: SavedPlayback::default(),
        })
    }

    async fn restore(mut self) -> Result<Arc<Self>, String> {
        if self.config.restore_queue {
            self.session = self.db.take_session(self.config.shuffle).await?;
        } else if self.config.shuffle {
            self.session.queue.toggle_shuffle();
        }
        Ok(Arc::new(self))
    }

    pub(super) fn start(self: Arc<Self>) -> Result<(Model, Task<Message>), (Language, String)> {
        let language = self.config.language;
        self.initialize().map_err(|error| (language, error))
    }

    fn initialize(self: Arc<Self>) -> Result<(Model, Task<Message>), String> {
        let Self {
            storage,
            mut config,
            db,
            client,
            session,
            accounts,
        } = Arc::try_unwrap(self).map_err(|_| "Повторная инициализация")?;
        let mut queue = session.queue;
        let providers = plugins::providers::builtins(db.clone(), client.clone())?;
        let mut saved = Vec::new();
        let (accounts, mut warning) = match accounts {
            Ok(ids) => (ids, None),
            Err(error) => (Vec::new(), Some(error)),
        };
        for service in providers.registered_remote() {
            if service.account().is_some() && accounts.iter().any(|id| id == service.id()) {
                saved.push(service.id());
            } else if service.account().is_some_and(|a| !a.signed_in()) {
                config.disabled_providers.insert(service.id().into());
            }
            if let Some(raw) = config.provider_urls.get(service.id())
                && let Err(error) = plugins::providers::validate_base_url(raw)
                    .and_then(|url| service.set_base_url(url))
            {
                warning = Some(format!("{} · {error}", service.name()));
            }
        }
        providers.apply_disabled(&config.disabled_providers);
        let filters = plugins::filters(&storage, &client);
        providers.configure_filters(&filters, config.block_ads);
        let (native, audio) =
            NativePlaybackEngine::new_tagged(storage.clone(), client.clone(), filters.clone())?;
        native.control(Control::Equalizer(config.equalizer.output()))?;
        let (manager, events) = DownloadManager::new(
            storage.clone(),
            db.clone(),
            client.clone(),
            filters.clone(),
            config.download_limit,
            providers.clone(),
        );
        queue.repeat = match config.repeat.as_str() {
            "one" => Repeat::One,
            "all" => Repeat::All,
            _ => Repeat::Off,
        };
        let mut model = Model {
            storage,
            db,
            providers,
            client,
            filters,
            config,
            preferences: preferences::State::default(),
            updates: updates::State::default(),
            line_focus: None,
            login: account::Login::default(),
            native,
            manager,
            downloads: transfers::List::default(),
            collecting: false,
            catalog: Catalog::default(),
            player: Playback::restore(queue, session.position_ms),
            lyrics: lyrics::State::default(),
            mini: mini::State::default(),
            equalizer_focus: None,
            fullscreen: fullscreen::Screen::default(),
            artwork: Artwork::default(),
            obs: obs::State::default(),
            saving: Saving::default(),
            dialog: None,
            notice: None,
            last_error_at: None,
            playlist_name: String::new(),
            link: String::new(),
            importing: 0,
        };
        if let Some(warning) = warning {
            model.notify(Err(warning));
        }
        let tasks = Task::batch([
            model.navigate(model.start_page()),
            model.restore_accounts(saved, session.resume),
            model.start_obs(),
            preferences::check_autostart(),
            Task::run(audio, |(revision, event)| Message::Audio(revision, event)),
            Task::run(events, |event| Message::Download(Box::new(event))),
            window::oldest()
                .and_then(crate::platform::window_handle)
                .map(Message::Handle),
        ]);
        Ok((model, tasks))
    }
}
