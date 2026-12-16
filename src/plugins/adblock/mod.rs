mod lists;

#[cfg(test)]
#[path = "../../../tests/plugins/adblock/mod.rs"]
mod tests;

use std::sync::{Arc, RwLock, RwLockReadGuard};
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
    queued: bool,
}

impl Refresh {
    fn finish(&mut self, result: Result<(), String>) -> Result<(), String> {
        let seconds = if result.is_ok() { 86_400 } else { 900 };
        self.completed = Instant::now();
        self.next = self.completed + Duration::from_secs(seconds);
        self.result = result.clone();
        result
    }
}

#[derive(Clone)]
pub struct AdBlock {
    storage: Storage,
    client: Client,
    engine: Arc<RwLock<Option<Engine>>>,
    refresh: Arc<Mutex<Refresh>>,
}

impl AdBlock {
    pub fn new(storage: Storage, client: Client) -> Self {
        Self {
            storage,
            client,
            engine: Arc::default(),
            refresh: Arc::new(Mutex::new(Refresh {
                completed: Instant::now(),
                next: Instant::now(),
                result: Ok(()),
                queued: false,
            })),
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
        if !force && self.rules().is_none() {
            match lists::cached(&self.storage).await {
                Ok(Some((engine, stale))) => {
                    self.install(engine);
                    if !stale {
                        return update.finish(Ok(()));
                    }
                }
                Ok(None) => {}
                Err(_) => eprintln!(r#"{{"event":"filter_cache_read_failed"}}"#),
            }
        }
        if force || self.rules().is_none() {
            return update.finish(self.load(force).await);
        }
        // Release the lock for other cold-start callers before the network refresh.
        if !update.queued {
            update.queued = true;
            let plugin = self.clone();
            tokio::spawn(async move {
                let mut state = plugin.refresh.lock().await;
                state.queued = false;
                if requested >= state.completed && state.finish(plugin.load(false).await).is_err() {
                    eprintln!(r#"{{"event":"filter_update_failed"}}"#);
                }
            });
        }
        Ok(())
    }

    fn install(&self, engine: Engine) {
        let previous = self
            .engine
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .replace(engine);
        drop(previous);
    }

    async fn load(&self, force: bool) -> Result<(), String> {
        let (engine, stale) = lists::load(&self.storage, &self.client, force).await?;
        self.install(engine);
        if stale {
            return Err("Не все фильтры обновлены. Применены доступные правила.".into());
        }
        Ok(())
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
}
