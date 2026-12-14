use super::*;
use crate::content_blocker::PublicResolver;
use crate::player::Repeat;
use crate::providers::{DirectProvider, LocalLibraryProvider, YouTubeMusicProvider};
use std::{sync::Arc, time::Duration};

pub struct Bootstrap {
    storage: Storage,
    config: Config,
    db: Database,
    client: reqwest::Client,
    queue: (Vec<Track>, usize, u64),
}

pub(super) fn load() -> Task<Message> {
    Task::perform(
        async {
            let (storage, config, db, client) =
                tokio::task::spawn_blocking(|| open(Storage::open()?))
                    .await
                    .map_err(|e| e.to_string())??;
            let queue = db.queue().await?;
            Ok(Arc::new(Bootstrap {
                storage,
                config,
                db,
                client,
                queue,
            }))
        },
        Message::Boot,
    )
}

fn open(storage: Storage) -> Result<(Storage, Config, Database, reqwest::Client), String> {
    let config = storage.config()?;
    let db = Database::open(&storage)?;
    let client = reqwest::Client::builder()
        .user_agent(concat!("Nightingale/", env!("CARGO_PKG_VERSION")))
        .https_only(true)
        .no_proxy()
        .dns_resolver(Arc::new(PublicResolver))
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(8))
        .read_timeout(Duration::from_secs(20))
        .pool_max_idle_per_host(4)
        .build()
        .map_err(|e| e.to_string())?;
    Ok((storage, config, db, client))
}

impl Bootstrap {
    #[cfg(feature = "desktop-test")]
    pub(super) fn isolated(storage: Storage) -> Result<Self, String> {
        let (storage, config, db, client) = open(storage)?;
        Ok(Self {
            storage,
            config,
            db,
            client,
            queue: (Vec::new(), 0, 0),
        })
    }

    pub(super) fn start(self: Arc<Self>) -> Result<(Model, Task<Message>), String> {
        let Self {
            storage,
            config,
            db,
            client,
            queue: (tracks, index, position),
        } = Arc::try_unwrap(self).map_err(|_| "Повторная инициализация")?;
        let mut providers = ProviderRegistry::default();
        providers.register(LocalLibraryProvider::new(db.clone()))?;
        providers.register(YouTubeMusicProvider::new(client.clone()))?;
        providers.register(DirectProvider)?;
        let blocker = ContentBlocker::new(storage.clone(), client.clone());
        for provider in providers.iter() {
            blocker.set_enabled(
                provider.id(),
                config.block_ads && provider.capabilities().filtering,
            );
        }
        let (native, audio) =
            NativePlaybackEngine::new(storage.clone(), client.clone(), blocker.clone())?;
        let (manager, events) = DownloadManager::new(
            storage.clone(),
            db.clone(),
            client.clone(),
            blocker.clone(),
            config.download_limit,
            providers.clone(),
        );
        let mut queue = Queue::restore(tracks, index);
        queue.repeat = match config.repeat.as_str() {
            "one" => Repeat::One,
            "all" => Repeat::All,
            _ => Repeat::Off,
        };
        if config.shuffle {
            queue.toggle_shuffle();
        }
        let mut model = Model {
            storage,
            db,
            providers,
            client,
            blocker,
            config,
            native,
            manager,
            downloads: BTreeMap::new(),
            catalog: Catalog::default(),
            player: Playback {
                position,
                duration: queue.current().map_or(0, |t| t.duration_ms),
                queue,
                ..Playback::default()
            },
            artwork: Artwork::default(),
            saving: Saving::default(),
            dialog: None,
            notice: None,
            window: None,
            full_size: Size::new(1150.0, 770.0),
            mini: false,
            playlist_name: String::new(),
            link: String::new(),
            importing: 0,
        };
        let tasks = Task::batch([
            model.navigate(Page::Home),
            Task::run(audio, Message::Audio),
            Task::run(events, |event| Message::Download(Box::new(event))),
            window::oldest().and_then(|id| Task::done(Message::Window(id))),
        ]);
        Ok((model, tasks))
    }
}
