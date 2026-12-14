mod lists;

#[cfg(test)]
#[path = "../../../tests/plugins/adblock/mod.rs"]
mod tests;

use std::sync::{RwLock, RwLockReadGuard};
use std::time::{Duration, Instant};

use adblock::Engine;
use adblock::request::Request;
use futures::future::BoxFuture;
use reqwest::Client;
use tokio::sync::Mutex;

use crate::network::RequestFilter;
use crate::storage::Storage;

struct Refresh {
    completed: Instant,
    next: Instant,
    result: Result<(), String>,
}

pub struct AdBlock {
    storage: Storage,
    client: Client,
    engine: RwLock<Option<Engine>>,
    refresh: Mutex<Refresh>,
}

impl AdBlock {
    pub fn new(storage: Storage, client: Client) -> Self {
        Self {
            storage,
            client,
            engine: RwLock::default(),
            refresh: Mutex::new(Refresh {
                completed: Instant::now(),
                next: Instant::now(),
                result: Ok(()),
            }),
        }
    }

    fn rules(&self) -> RwLockReadGuard<'_, Option<Engine>> {
        self.engine.read().unwrap_or_else(|e| e.into_inner())
    }

    /// An update never takes the matching lock during network I/O or parsing.
    async fn update(&self, force: bool) -> Result<(), String> {
        let requested = Instant::now();
        let mut update = match self.refresh.try_lock() {
            Ok(update) => update,
            // Media can use the installed rules while another request updates them.
            Err(_) if !force && self.rules().is_some() => return Ok(()),
            Err(_) => self.refresh.lock().await,
        };
        if requested < update.next && (!force || requested < update.completed) {
            return update.result.clone();
        }
        update.result = match lists::load(&self.storage, &self.client, force).await {
            Ok((engine, stale)) => {
                let previous = self
                    .engine
                    .write()
                    .unwrap_or_else(|e| e.into_inner())
                    .replace(engine);
                drop(previous);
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
}

impl RequestFilter for AdBlock {
    fn refresh(&self, force: bool) -> BoxFuture<'_, Result<(), String>> {
        Box::pin(self.update(force))
    }

    fn blocked(&self, _provider: &str, url: &str, source: &str, kind: &str) -> bool {
        let rules = self.rules();
        let Some(engine) = rules.as_ref() else {
            return false;
        };
        Request::new(url, source, kind, "get")
            .is_ok_and(|request| engine.check_network_request(&request).should_block())
    }

    /// Return selectors as data only. Never run filter-provided scripts.
    fn dom_selectors(&self, url: &str, classes: &[&str], ids: &[&str]) -> Vec<String> {
        let rules = self.rules();
        let Some(engine) = rules.as_ref() else {
            return Vec::new();
        };
        let mut resources = engine.url_cosmetic_resources(url);
        if !resources.generichide {
            let generic = engine.hidden_class_id_selectors(classes, ids, &resources.exceptions);
            resources.hide_selectors.extend(generic);
        }
        resources
            .hide_selectors
            .into_iter()
            .filter(|s| !s.contains(['{', '}', '<', ';', '@']))
            .collect()
    }
}
