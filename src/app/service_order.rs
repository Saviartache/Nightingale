use super::Model;
use crate::plugins::providers::MusicProvider;

pub(super) const SHORTCUTS: usize = 6;

#[cfg(test)]
#[path = "../../tests/app/service_order.rs"]
pub(super) mod tests;

impl Model {
    pub(super) fn sidebar_services(&self) -> Vec<&dyn MusicProvider> {
        let order = &self.config.service_order;
        let rank = |id: &str| order.iter().position(|key| key == id).unwrap_or(usize::MAX);
        let letters = |name: &'static str| {
            self.config
                .language
                .provider(name)
                .chars()
                .flat_map(char::to_lowercase)
        };
        let mut services: Vec<_> = self.providers.services().collect();
        services.sort_unstable_by(|a, b| {
            rank(a.id())
                .cmp(&rank(b.id()))
                .then_with(|| letters(a.name()).cmp(letters(b.name())))
                .then_with(|| a.id().cmp(b.id()))
        });
        services
    }

    pub(super) fn prioritize_shortcuts(&self, services: &mut [&dyn MusicProvider]) {
        if self.catalog.services_expanded || services.len() <= SHORTCUTS {
            return;
        }
        if self.config.service_order.is_empty() {
            services.sort_by_key(|provider| {
                let caps = provider.capabilities();
                (!caps.playback, !caps.search)
            });
        }
        if let Some(active) = self.catalog.page.service_id()
            && let Some(index) = services.iter().position(|p| p.id() == active)
            && index >= SHORTCUTS
        {
            services[SHORTCUTS - 1..=index].rotate_right(1);
        }
    }

    pub(super) fn move_service(&mut self, from: &str, to: &str) {
        if from == to {
            return;
        }
        let mut services = self.sidebar_services();
        self.prioritize_shortcuts(&mut services);
        let position = |id: &str| services.iter().position(|service| service.id() == id);
        let (Some(source), Some(target)) = (position(from), position(to)) else {
            return;
        };
        let moved = services.remove(source);
        services.insert(target, moved);
        let mut order: Vec<_> = services.iter().map(|p| p.id().to_owned()).collect();
        // Keep the slots of disabled plugins when rearranging the visible rows.
        for (index, id) in self.config.service_order.iter().enumerate() {
            if self.providers.is_disabled(id) && !order.contains(id) {
                order.insert(index.min(order.len()), id.clone());
            }
        }
        self.config.service_order = order;
    }
}
