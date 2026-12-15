use super::{CatalogItem, LOCAL_LIBRARY, MusicProvider, ProviderBadge, local};
use crate::core::{PlaybackSource, Track};
use reqwest::Url;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

struct Registration {
    provider: Box<dyn MusicProvider>,
    disabled: AtomicBool,
}

impl Registration {
    fn configured(&self) -> Option<&dyn MusicProvider> {
        (!self.disabled.load(Ordering::Relaxed)).then_some(self.provider.as_ref())
    }

    fn enabled(&self) -> Option<&dyn MusicProvider> {
        let provider = self.configured()?;
        provider
            .account()
            .is_none_or(|a| a.signed_in())
            .then_some(provider)
    }
}

#[derive(Clone, Default)]
pub struct ProviderRegistry(Arc<BTreeMap<&'static str, Arc<Registration>>>);

impl ProviderRegistry {
    pub fn register(&mut self, provider: impl MusicProvider + 'static) -> Result<(), String> {
        let id = provider.id();
        if id.is_empty() || self.0.contains_key(id) {
            return Err("Неверный или занятый идентификатор провайдера".into());
        }
        let registration = Registration {
            provider: Box::new(provider),
            disabled: AtomicBool::new(false),
        };
        Arc::make_mut(&mut self.0).insert(id, Arc::new(registration));
        Ok(())
    }

    pub fn apply_disabled(&self, disabled: &BTreeSet<String>) {
        for (&id, entry) in self.0.iter() {
            let disable = id != LOCAL_LIBRARY && disabled.contains(id);
            let was_disabled = entry.disabled.swap(disable, Ordering::Relaxed);
            if disable
                && !was_disabled
                && let Some(account) = entry.provider.account()
            {
                account.sign_out();
            }
        }
    }

    pub(crate) fn is_disabled(&self, id: &str) -> bool {
        self.0
            .get(id)
            .is_some_and(|entry| entry.enabled().is_none())
    }

    pub fn get(&self, id: &str) -> Result<&dyn MusicProvider, String> {
        let entry = self
            .0
            .get(id)
            .ok_or_else(|| format!("Нет провайдера {id}"))?;
        if let Some(provider) = entry.enabled() {
            return Ok(provider);
        }
        let action = if entry.configured().is_some() {
            "Войдите в"
        } else {
            "Включите"
        };
        Err(format!(
            "{action} «{}» в настройках провайдеров",
            entry.provider.name()
        ))
    }

    #[cfg(feature = "desktop")]
    pub(crate) fn registered_service(&self, id: &str) -> Option<&dyn MusicProvider> {
        let entry = self.0.get(id)?;
        (id != LOCAL_LIBRARY).then_some(entry.provider.as_ref())
    }

    pub fn find(&self, id: &str) -> Option<&dyn MusicProvider> {
        self.0.get(id)?.enabled()
    }

    pub fn badge<'a>(&'a self, track: &'a Track) -> ProviderBadge<'a> {
        if let Some(entry) = self.0.get(track.provider.as_str()) {
            return entry.provider.badge(track);
        }
        ProviderBadge {
            name: "Сервис недоступен",
            label: local::format_label(&track.format).unwrap_or("Аудио"),
            icon: None,
            accent: None,
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = &dyn MusicProvider> {
        self.0.values().filter_map(|entry| entry.enabled())
    }

    pub fn registered_remote(&self) -> impl Iterator<Item = &dyn MusicProvider> {
        self.0
            .values()
            .map(|entry| entry.provider.as_ref())
            .filter(|p| p.id() != LOCAL_LIBRARY)
    }

    pub fn local(&self) -> Result<&dyn MusicProvider, String> {
        self.get(LOCAL_LIBRARY)
    }

    pub fn remote(&self) -> impl Iterator<Item = &dyn MusicProvider> {
        self.iter().filter(|p| p.id() != LOCAL_LIBRARY)
    }

    pub fn services(&self) -> impl Iterator<Item = &dyn MusicProvider> {
        self.remote().filter(|p| {
            let caps = p.capabilities();
            caps.recommendations || caps.external_link
        })
    }

    pub fn configure_filters(&self, filters: &crate::network::Filters, enabled: bool) {
        if filters.is_empty() {
            return;
        }
        for entry in self.0.values() {
            let active = enabled && entry.enabled().is_some_and(|p| p.capabilities().filtering);
            filters.set_enabled(entry.provider.id(), active);
        }
    }

    #[cfg(any(feature = "desktop", feature = "spotify"))]
    pub(crate) fn external_query(raw: &str) -> Result<&str, String> {
        let query = raw.trim();
        if raw.len() > 1024
            || raw.chars().any(char::is_control)
            || matches!(query, "." | "..")
            || query.contains("//")
            || query.contains('\\')
            || Url::parse(query).is_ok()
            || query.split_whitespace().any(|part| {
                part.split_once(['/', '?', '#'])
                    .is_some_and(|(host, _)| host.contains('.'))
            })
        {
            return Err("Для поиска на сайте введите название или исполнителя".into());
        }
        Ok(query)
    }

    pub fn can_stream(&self, track: &Track) -> bool {
        track.provider != LOCAL_LIBRARY
            && self
                .find(&track.provider)
                .is_some_and(|p| p.capabilities().playback)
    }

    #[cfg(feature = "desktop")]
    pub(crate) fn external_only(&self, track: &Track) -> bool {
        track.local_path.is_none()
            && self.0.get(track.provider.as_str()).is_some_and(|entry| {
                let caps = entry.provider.capabilities();
                caps.external_link && !caps.playback
            })
    }

    pub fn track_link(&self, raw: &str) -> Result<Track, String> {
        let url = parse_url(raw).ok_or("Нужна публичная HTTPS-ссылка без учётных данных")?;
        let services = self
            .0
            .values()
            .filter_map(|entry| entry.configured())
            .filter(|p| !p.capabilities().file_links);
        let files = self.iter().filter(|p| p.capabilities().file_links);
        for provider in services.chain(files) {
            if provider.account().is_some_and(|a| !a.signed_in())
                && (provider.playlist_link(&url).is_some() || provider.catalog_link(&url).is_some())
            {
                self.get(provider.id())?;
            }
            let Some(track) = provider.track_link(&url)? else {
                continue;
            };
            self.get(provider.id())?;
            if track.provider != provider.id() || track.id.is_empty() || track.source_id.is_empty()
            {
                return Err("Провайдер вернул неверный идентификатор трека".into());
            }
            return Ok(track);
        }
        Err("Ссылка не поддерживается".into())
    }

    pub fn playlist_link(&self, raw: &str) -> Option<(&'static str, String)> {
        let url = parse_url(raw)?;
        self.iter()
            .filter(|p| p.capabilities().playlists)
            .find_map(|p| p.playlist_link(&url).map(|id| (p.id(), id)))
    }

    pub fn catalog_link(&self, raw: &str) -> Option<(&'static str, CatalogItem)> {
        let url = parse_url(raw)?;
        self.remote().find_map(|provider| {
            let item = provider.catalog_link(&url)?;
            (provider.capabilities().supports(item.kind) && !item.id.is_empty())
                .then(|| (provider.id(), item))
        })
    }

    pub fn artwork_url(&self, provider: &str, raw: &str) -> Option<Url> {
        let url = parse_url(raw)?;
        self.find(provider)?.allows_artwork(&url).then_some(url)
    }

    pub fn bookmark(&self, track: &Track) -> Track {
        // Disabled services still own the serialization rules for saved queue entries.
        self.0
            .get(track.provider.as_str())
            .map_or_else(|| track.clone(), |entry| entry.provider.bookmark(track))
    }

    pub async fn resolve(&self, track: Track, online: bool) -> Result<PlaybackSource, String> {
        if !online && let Some(path) = track.local_path {
            return Ok(PlaybackSource::Local(path));
        }
        let provider = self.get(&track.provider)?;
        if !provider.capabilities().playback {
            return Err("Провайдер не поддерживает воспроизведение".into());
        }
        let source = provider.play(track).await?;
        let owner = match &source {
            PlaybackSource::Direct(id, _) | PlaybackSource::Preview(id, _) => *id,
            PlaybackSource::Segments(stream) => stream.0.provider(),
            PlaybackSource::Fragments(stream) => stream.0.provider(),
            PlaybackSource::Local(_) => provider.id(),
        };
        if owner != provider.id() {
            return Err("Провайдер вернул поток другого сервиса".into());
        }
        Ok(source)
    }
}

pub fn validate_base_url(raw: &str) -> Result<Url, String> {
    let invalid = "Укажите публичный HTTPS-адрес без пути, параметров и учётных данных";
    let raw = raw.trim();
    let url = crate::network::public_url(raw).map_err(|_| invalid)?;
    let host = url.domain().ok_or(invalid)?;
    if url.path() != "/"
        || host.len() > 253
        || host.split('.').any(|label| {
            label.is_empty()
                || label.len() > 63
                || label.starts_with('-')
                || label.ends_with('-')
                || !label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
        || !raw
            .trim_end_matches('/')
            .eq_ignore_ascii_case(url.as_str().trim_end_matches('/'))
    {
        return Err(invalid.into());
    }
    Ok(url)
}

pub(super) fn parse_url(link: &str) -> Option<Url> {
    if link.len() > 8192 || link.chars().any(char::is_control) {
        return None;
    }
    let url = Url::parse(link).ok()?;
    if url.scheme() != "https"
        || url.domain().is_none()
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return None;
    }
    Some(url)
}
