use futures::future::BoxFuture;
use std::collections::HashSet;
use std::sync::{Arc, RwLock};

#[cfg(test)]
#[path = "../../tests/network/filters.rs"]
mod tests;

/// Filters can veto requests but cannot bypass URL or DNS policy.
pub trait RequestFilter: Send + Sync {
    fn blocked(&self, provider: &str, url: &str, source: &str, kind: &str) -> bool;

    fn refresh(&self, _force: bool) -> BoxFuture<'_, Result<(), String>> {
        Box::pin(std::future::ready(Ok(())))
    }

    fn dom_selectors(&self, _url: &str, _classes: &[&str], _ids: &[&str]) -> Vec<String> {
        Vec::new()
    }
}

#[derive(Clone, Default)]
pub struct Filters {
    plugins: Arc<Vec<Arc<dyn RequestFilter>>>,
    disabled: Arc<RwLock<HashSet<String>>>,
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
        if !self.enabled(provider) {
            return Vec::new();
        }
        let mut selectors: Vec<_> = self
            .plugins
            .iter()
            .flat_map(|plugin| plugin.dom_selectors(url, classes, ids))
            .collect();
        selectors.sort_unstable();
        selectors.dedup();
        selectors
    }
}
