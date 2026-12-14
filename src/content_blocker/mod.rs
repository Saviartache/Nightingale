mod lists;
mod network;

use std::collections::HashSet;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use adblock::Engine;
use adblock::request::Request;
use reqwest::Client;
use tokio::sync::Mutex;

use crate::storage::Storage;

pub(crate) use network::stream_url;
pub use network::{PublicResolver, public_url};

#[derive(Default)]
struct Rules {
    engine: Option<Engine>,
    disabled: HashSet<String>,
}

struct Refresh {
    completed: Instant,
    next: Instant,
    result: Result<(), String>,
}

#[derive(Clone)]
pub struct ContentBlocker {
    storage: Storage,
    client: Client,
    rules: Arc<RwLock<Rules>>,
    refresh: Arc<Mutex<Refresh>>,
}

impl std::fmt::Debug for ContentBlocker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ContentBlocker").finish_non_exhaustive()
    }
}

impl ContentBlocker {
    pub fn new(storage: Storage, client: Client) -> Self {
        Self {
            storage,
            client,
            rules: Arc::default(),
            refresh: Arc::new(Mutex::new(Refresh {
                completed: Instant::now(),
                next: Instant::now(),
                result: Ok(()),
            })),
        }
    }

    pub fn set_enabled(&self, provider: &str, enabled: bool) {
        let mut rules = self.rules.write().unwrap_or_else(|e| e.into_inner());
        if enabled {
            rules.disabled.remove(provider);
        } else {
            rules.disabled.insert(provider.to_owned());
        }
    }

    pub fn enabled(&self, provider: &str) -> bool {
        let rules = self.rules.read().unwrap_or_else(|e| e.into_inner());
        !rules.disabled.contains(provider)
    }

    /// An update never takes the matching lock during network I/O or parsing.
    pub async fn refresh(&self) -> Result<(), String> {
        self.update(false).await
    }

    pub async fn force_refresh(&self) -> Result<(), String> {
        self.update(true).await
    }

    async fn update(&self, force: bool) -> Result<(), String> {
        let requested = Instant::now();
        let mut update = self.refresh.lock().await;
        if requested < update.next && (!force || requested < update.completed) {
            return update.result.clone();
        }
        update.result = match lists::load(&self.storage, &self.client, force).await {
            Ok((engine, stale)) => {
                let mut rules = self.rules.write().unwrap_or_else(|e| e.into_inner());
                rules.engine = Some(engine);
                if stale {
                    Err("Не все фильтры обновлены. Применены доступные правила.".into())
                } else {
                    Ok(())
                }
            }
            Err(error) => Err(error),
        };
        let seconds = if update.result.is_ok() { 86_400 } else { 900 };
        update.completed = Instant::now();
        update.next = update.completed + Duration::from_secs(seconds);
        update.result.clone()
    }

    pub fn blocked(&self, provider: &str, url: &str, source: &str, kind: &str) -> bool {
        let rules = self.rules.read().unwrap_or_else(|e| e.into_inner());
        let Some(engine) = &rules.engine else {
            return false;
        };
        !rules.disabled.contains(provider)
            && Request::new(url, source, kind, "get")
                .is_ok_and(|request| engine.check_network_request(&request).should_block())
    }

    /// Return selectors as data only. Never run filter-provided scripts.
    pub fn selectors(&self, provider: &str, url: &str) -> Vec<String> {
        self.dom_selectors(provider, url, &[], &[])
    }

    pub fn dom_selectors(
        &self,
        provider: &str,
        url: &str,
        classes: &[&str],
        ids: &[&str],
    ) -> Vec<String> {
        let rules = self.rules.read().unwrap_or_else(|e| e.into_inner());
        let Some(engine) = &rules.engine else {
            return Vec::new();
        };
        if rules.disabled.contains(provider) {
            return Vec::new();
        }
        let mut resources = engine.url_cosmetic_resources(url);
        if !resources.generichide {
            let generic = engine.hidden_class_id_selectors(classes, ids, &resources.exceptions);
            resources.hide_selectors.extend(generic);
        }
        let mut selectors: Vec<_> = resources
            .hide_selectors
            .into_iter()
            .filter(|s| !s.contains(['{', '}', '<', ';', '@']))
            .collect();
        selectors.sort_unstable();
        selectors
    }
}
