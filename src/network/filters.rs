use futures::future::BoxFuture;
use std::collections::HashSet;
use std::sync::{Arc, Once, RwLock};

#[cfg(test)]
#[path = "../../tests/network/filters.rs"]
mod tests;

/// Filters can veto requests but cannot bypass URL or DNS policy.
pub trait RequestFilter: Send + Sync {
    fn blocked(&self, provider: &str, url: &str, source: &str, kind: &str) -> bool;

    fn refresh(&self, _force: bool) -> BoxFuture<'_, Result<(), String>> {
        Box::pin(std::future::ready(Ok(())))
    }
}

#[derive(Clone, Default)]
pub struct Filters {
    plugins: Arc<Vec<Arc<dyn RequestFilter>>>,
    disabled: Arc<RwLock<HashSet<String>>>,
    preparation: Arc<Once>,
}

impl Filters {
    pub fn is_empty(&self) -> bool {
        self.plugins.is_empty()
    }

    #[must_use]
    pub fn with(mut self, filter: impl RequestFilter + 'static) -> Self {
        Arc::make_mut(&mut self.plugins).push(Arc::new(filter));
        self
    }

    pub fn set_enabled(&self, provider: &str, enabled: bool) {
        let mut disabled = self.disabled.write().unwrap_or_else(|e| e.into_inner());
        if enabled {
            disabled.remove(provider);
        } else {
            disabled.insert(provider.to_owned());
        }
    }

    pub fn enabled(&self, provider: &str) -> bool {
        !self.plugins.is_empty()
            && !self
                .disabled
                .read()
                .unwrap_or_else(|e| e.into_inner())
                .contains(provider)
    }

    /// Overlap the first refresh with catalog or source lookup. Media requests
    /// still await the initial rules and check the URL in the engine.
    pub fn prepare(&self, provider: &str) {
        if self.preparation.is_completed() || !self.enabled(provider) {
            return;
        }
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        self.preparation.call_once(|| {
            let filters = self.clone();
            runtime.spawn(async move {
                if filters.refresh().await.is_err() {
                    eprintln!(r#"{{"event":"filter_update_failed"}}"#);
                }
            });
        });
    }

    pub async fn refresh(&self) -> Result<(), String> {
        self.update(false).await
    }

    pub async fn force_refresh(&self) -> Result<(), String> {
        self.update(true).await
    }

    async fn update(&self, force: bool) -> Result<(), String> {
        let mut result = Ok(());
        for plugin in self.plugins.iter() {
            // A stale filter must not prevent independent plugins from updating.
            result = result.and(plugin.refresh(force).await);
        }
        result
    }

    pub fn blocked(&self, provider: &str, url: &str, source: &str, kind: &str) -> bool {
        self.enabled(provider)
            && self
                .plugins
                .iter()
                .any(|plugin| plugin.blocked(provider, url, source, kind))
    }
}
