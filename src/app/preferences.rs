use super::*;

#[cfg(test)]
#[path = "../../tests/app/preferences.rs"]
mod tests;

impl Model {
    pub(super) fn set_sidebar(&mut self, id: &'static str, visible: bool) {
        if visible {
            self.config.hidden_sidebar.remove(id);
        } else {
            self.config.hidden_sidebar.insert(id.into());
        }
    }

    pub(super) fn set_provider(&mut self, id: &'static str, enabled: bool) -> Task<Message> {
        if !self.providers.registered_remote().any(|p| p.id() == id)
            || self.providers.find(id).is_some() == enabled
        {
            return Task::none();
        }
        if enabled {
            self.config.disabled_providers.remove(id);
        } else {
            if !self.saving.stopped
                && let Err(error) = self.manager.pause_provider(id)
            {
                return self.error(error);
            }
            self.config.disabled_providers.insert(id.into());
        }
        self.providers
            .apply_disabled(&self.config.disabled_providers);
        self.providers
            .configure_filters(&self.filters, self.config.block_ads);
        if !enabled {
            let current = self.player.queue.current();
            if current.is_some_and(|t| t.provider == id)
                && (self.player.starting() || self.player.active && self.player.streaming)
            {
                self.stop();
            }
            self.clear_audio_cache();
        }
        let refresh = match self.catalog.page {
            Page::Service(provider) | Page::PublicPlaylist(provider, _)
                if provider == id && !enabled =>
            {
                self.navigate(self.start_page())
            }
            Page::Settings | Page::Downloads | Page::Queue => self.load_art(),
            _ => self.load(false),
        };
        Task::batch([refresh, self.prefetch()])
    }
}
