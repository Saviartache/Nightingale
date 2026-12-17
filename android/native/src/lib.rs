mod artwork;
mod catalog;
mod client;
#[cfg(target_os = "android")]
mod jni;
mod player;

pub use client::Client;
use nightingale::core::Track;
use nightingale::database::Database;
use nightingale::i18n::Language;
use nightingale::network::{self, Filters};
use nightingale::plugins::{self, providers::ProviderRegistry};
use nightingale::storage::Storage;
use serde_json::{Value, json};
use std::path::PathBuf;
use tokio::sync::mpsc;

#[derive(Clone)]
struct Services {
    storage: Storage,
    db: Database,
    client: reqwest::Client,
    providers: ProviderRegistry,
    search_artists: bool,
    filters: Filters,
    events: mpsc::Sender<String>,
}

struct Command {
    action: String,
    value: String,
    number: i64,
}

enum Selection {
    Play {
        tracks: Vec<Track>,
        index: usize,
        append: bool,
    },
    Change(Box<Track>),
    SignedOut(&'static str),
}

impl Services {
    fn new(root: PathBuf, events: mpsc::Sender<String>) -> Result<Self, String> {
        let storage = Storage::at(root)?;
        let db = Database::open(&storage)?;
        let client = network::client()?;
        let providers = plugins::providers::builtins(db.clone(), client.clone())?;
        let filters = plugins::filters(&storage, &client);
        let config = storage.config()?;
        providers.apply_disabled(&config.disabled_providers);
        providers.configure_filters(&filters, config.block_ads);
        Ok(Self {
            storage,
            db,
            client,
            providers,
            search_artists: config.search_artists,
            filters,
            events,
        })
    }

    async fn emit(&self, value: Value) {
        if self.events.send(value.to_string()).await.is_err() {
            eprintln!("Android event stream closed");
        }
    }

    async fn notice(&self, message: impl AsRef<str>) {
        let ru = message.as_ref();
        self.emit(json!({
            "type": "message", "message": ru, "messageEn": Language::En.message(ru),
        }))
        .await;
    }
}

fn track(services: &Services, item: &Track) -> Value {
    let artwork = artwork::reference(services, item);
    let badge = services.providers.badge(item);
    let service = badge.accent.zip(badge.icon).map(|([r, g, b], icon)| {
        json!({
            "name": badge.label, "icon": u32::from(icon),
            "rgb": u32::from_be_bytes([0, r, g, b]),
        })
    });
    json!({
        "id": item.id, "title": item.title, "artist": item.artist, "album": item.album,
        "duration": item.duration_ms, "artwork": artwork, "favorite": item.favorite,
        "provider": item.provider, "local": item.local_path.is_some(), "quality": item.quality,
        "service": service,
    })
}
