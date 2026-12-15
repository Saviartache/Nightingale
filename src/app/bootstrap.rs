use super::*;
use crate::core::engine::{Control, PlaybackEngine};
use crate::core::queue::Repeat;
use crate::database::SavedPlayback;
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
}

pub(super) fn load() -> Task<Message> {
    Task::perform(
        async {
            let boot = tokio::task::spawn_blocking(|| Bootstrap::isolated(Storage::open()?))
                .await
                .map_err(|e| e.to_string())??;
            boot.restore().await
        },
        Message::Boot,
    )
}

impl Bootstrap {
    pub(super) fn isolated(storage: Storage) -> Result<Self, String> {
        Ok(Self {
            config: storage.config()?,
            db: Database::open(&storage)?,
            client: crate::network::client()?,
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

    pub(super) fn start(self: Arc<Self>) -> Result<(Model, Task<Message>), String> {
        let Self {
            storage,
            mut config,
            db,
            client,
            session,
        } = Arc::try_unwrap(self).map_err(|_| "Повторная инициализация")?;
        let mut queue = session.queue;
        let providers = plugins::providers::builtins(db.clone(), client.clone())?;
        let mut warning = None;
        for service in providers.registered_remote() {
            if service.account().is_some_and(|a| !a.signed_in()) {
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
            login: account::Login::default(),
            native,
            manager,
            downloads: BTreeMap::new(),
            catalog: Catalog::default(),
            player: Playback::restore(queue, session.position_ms),
            mini: mini::State::default(),
            equalizer_focus: None,
            fullscreen: fullscreen::Screen::default(),
            artwork: Artwork::default(),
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
            if session.resume {
                model.resume_playback()
            } else {
                Task::none()
            },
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
