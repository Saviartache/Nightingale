use super::*;
use crate::core::queue::Repeat;
use crate::plugins;
use std::sync::Arc;

pub struct Bootstrap {
    storage: Storage,
    config: Config,
    db: Database,
    client: reqwest::Client,
    queue: (Queue, u64),
    isolated: bool,
}

pub(super) fn load() -> Task<Message> {
    Task::perform(
        async {
            let (storage, config, db, client) =
                tokio::task::spawn_blocking(|| open(Storage::open()?))
                    .await
                    .map_err(|e| e.to_string())??;
            let queue = if config.restore_queue {
                db.playback(config.shuffle).await?
            } else {
                let mut queue = Queue::default();
                if config.shuffle {
                    queue.toggle_shuffle();
                }
                (queue, 0)
            };
            Ok(Arc::new(Bootstrap {
                storage,
                config,
                db,
                client,
                queue,
                isolated: false,
            }))
        },
        Message::Boot,
    )
}

fn open(storage: Storage) -> Result<(Storage, Config, Database, reqwest::Client), String> {
    let config = storage.config()?;
    let db = Database::open(&storage)?;
    let client = crate::network::client()?;
    Ok((storage, config, db, client))
}

impl Bootstrap {
    #[cfg(any(test, feature = "desktop-test"))]
    pub(super) fn isolated(storage: Storage) -> Result<Self, String> {
        let (storage, config, db, client) = open(storage)?;
        Ok(Self {
            storage,
            config,
            db,
            client,
            queue: (Queue::default(), 0),
            isolated: true,
        })
    }

    pub(super) fn start(self: Arc<Self>) -> Result<(Model, Task<Message>), String> {
        let Self {
            storage,
            config,
            db,
            client,
            queue: (mut queue, position),
            isolated,
        } = Arc::try_unwrap(self).map_err(|_| "Повторная инициализация")?;
        let providers = plugins::providers::builtins(db.clone(), client.clone())?;
        providers.apply_disabled(&config.disabled_providers);
        let filters = plugins::filters(&storage, &client);
        providers.configure_filters(&filters, config.block_ads);
        let (native, audio) =
            NativePlaybackEngine::new_tagged(storage.clone(), client.clone(), filters.clone())?;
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
            account: account::Session::default(),
            native,
            manager,
            downloads: BTreeMap::new(),
            catalog: Catalog::default(),
            player: Playback::restore(queue, position),
            fullscreen: fullscreen::Screen::default(),
            artwork: Artwork::default(),
            saving: Saving::default(),
            dialog: None,
            notice: None,
            playlist_name: String::new(),
            link: String::new(),
            importing: 0,
        };
        let tasks = Task::batch([
            model.navigate(model.start_page()),
            preferences::check_autostart(),
            if isolated {
                Task::none()
            } else {
                model.restore_account()
            },
            Task::run(audio, |(revision, event)| Message::Audio(revision, event)),
            Task::run(events, |event| Message::Download(Box::new(event))),
            window::oldest()
                .and_then(crate::platform::window_handle)
                .map(Message::Handle),
        ]);
        Ok((model, tasks))
    }
}
