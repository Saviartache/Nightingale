use super::super::{
    AudioSource, CatalogItem, CatalogKind, CatalogPage, ProviderBadge, ProviderCapabilities,
};
use super::{
    Call, Client, INVALID, MusicProvider, Playback, Site, Track, UNAVAILABLE, Url, links, web,
};
use crate::core::PlaybackSource;

fn query_size(text: &str, offset: usize, limit: usize) -> Result<usize, String> {
    if text.is_empty() || offset >= 200 || limit == 0 {
        return Ok(0);
    }
    if text.len() > 1024
        || text.chars().any(char::is_control)
        || text.contains("//")
        || Url::parse(text).is_ok()
    {
        return Err("Недопустимый поисковый запрос".into());
    }
    Ok(limit.min(200 - offset))
}

pub(super) struct Provider {
    pub(super) site: &'static Site,
    pub(super) client: Client,
    pub(super) results: super::index::Results,
}

impl Provider {
    fn original(&self, track: &Track) -> Result<Url, String> {
        let (owner, key) = track.id.split_once(':').ok_or(INVALID)?;
        if owner != self.id() || owner != track.provider || key != track.source_id {
            return Err(INVALID.into());
        }
        self.site.url(key)
    }

    pub(super) fn artwork(&self, raw: &str) -> Option<String> {
        let mut url = Url::parse(raw).ok()?;
        if self.id() != "jamendo" {
            url.set_query(None);
        }
        self.allows_artwork(&url).then(|| url.into())
    }

    pub(super) async fn get(&self, url: Url) -> Result<String, String> {
        web::fetch(self.client.get(url), self.name(), 4 * 1024 * 1024).await
    }
}

impl MusicProvider for Provider {
    fn id(&self) -> &'static str {
        self.site.id
    }

    fn name(&self) -> &'static str {
        self.site.name
    }

    fn icon(&self) -> Option<char> {
        Some(self.site.icon)
    }

    fn service_badge(&self) -> ProviderBadge<'static> {
        ProviderBadge::branded(self, self.name(), self.site.accent)
    }

    fn unavailable_reason(&self) -> Option<&'static str> {
        match self.site.playback {
            Playback::Full => None,
            Playback::Subscription => Some("По подписке · вход в Nightingale пока недоступен"),
            Playback::Unavailable => Some("Полное воспроизведение пока недоступно"),
        }
    }

    fn description(&self) -> &'static str {
        if let Some(reason) = self.unavailable_reason() {
            return reason;
        }
        match self.id() {
            "radio101" => "Поиск станций и прямой эфир",
            "promodj" => "Поиск, воспроизведение и доступные загрузки",
            "jamendo" => "Поиск через CCMusic Search, воспроизведение с Jamendo",
            _ if self.site.search => "Поиск и воспроизведение",
            _ if self.site.chart => "Подборки и воспроизведение",
            _ => "Полные записи из открытой медиатеки",
        }
    }

    fn capabilities(&self) -> ProviderCapabilities {
        let playback = self.site.playback == Playback::Full;
        ProviderCapabilities {
            metadata: true,
            search: self.site.search,
            recommendations: self.site.chart,
            artists: self.site.catalog.is_some_and(|c| c.artists),
            albums: self.site.catalog.is_some_and(|c| c.albums),
            playlists: self.site.playlists.is_some(),
            playback,
            download: self.id() == "promodj",
            filtering: playback,
            temporary_urls: playback,
            ..Default::default()
        }
    }

    fn track_link(&self, url: &Url) -> Result<Option<Track>, String> {
        Ok(self.site.key(url).map(|key| self.site.track(key)))
    }

    fn catalog_link(&self, url: &Url) -> Option<CatalogItem> {
        let catalog = self.site.catalog?;
        self.site.owns(url).then_some(())?;
        let (kind, id) = (catalog.parse)(url)?;
        Some(CatalogItem {
            kind,
            id,
            title: String::new(),
            subtitle: String::new(),
        })
    }

    fn playlist_link(&self, url: &Url) -> Option<String> {
        let lists = self.site.playlists?;
        self.site.owns(url).then_some(())?;
        (lists.parse)(url)
    }

    fn playlist(&self, id: String) -> Call<'_, Vec<Track>> {
        Box::pin(async move {
            let lists = self.site.playlists.ok_or(INVALID)?;
            let url = self.site.address(&id)?;
            if (lists.parse)(&url).as_deref() != Some(&id) {
                return Err(INVALID.into());
            }
            (lists.load)(self, id, url).await
        })
    }

    fn browse(&self, item: CatalogItem) -> Call<'_, CatalogPage> {
        Box::pin(async move {
            let catalog = self.site.catalog.ok_or(INVALID)?;
            let url = self.site.address(&item.id)?;
            if !(catalog.parse)(&url).is_some_and(|(kind, id)| item.kind == kind && item.id == id) {
                return Err(INVALID.into());
            }
            (catalog.browse)(self, item, url).await
        })
    }

    fn search_catalog(
        &self,
        kind: CatalogKind,
        query: String,
        offset: usize,
        limit: usize,
    ) -> Call<'_, Vec<CatalogItem>> {
        Box::pin(async move {
            let query = query.trim();
            let limit = query_size(query, offset, limit)?;
            if limit == 0 {
                return Ok(Vec::new());
            }
            let catalog = self.site.catalog.ok_or(INVALID)?;
            if !self.capabilities().supports(kind) {
                return Err(INVALID.into());
            }
            (catalog.search)(self, kind, query.to_owned(), offset, limit).await
        })
    }

    fn allows_artwork(&self, url: &Url) -> bool {
        links::safe(url)
            && url.fragment().is_none()
            && url
                .domain()
                .is_some_and(|host| self.site.artwork.contains(&host))
            && if self.id() == "jamendo" {
                super::jamendo::artwork(url)
            } else {
                url.path() != "/" && url.query().is_none()
            }
    }

    fn metadata(&self, id: String) -> Call<'_, Track> {
        Box::pin(async move {
            let key = id
                .strip_prefix(self.id())
                .and_then(|s| s.strip_prefix(':'))
                .unwrap_or(&id);
            let url = self.site.url(key)?;
            let track = self.site.track(key.to_owned());
            let details = (self.site.load)(self, track, url).await?;
            Ok(details.track)
        })
    }

    fn search(&self, query: String, offset: usize, limit: usize) -> Call<'_, Vec<Track>> {
        Box::pin(async move {
            let query = query.trim();
            let limit = query_size(query, offset, limit)?;
            if limit == 0 {
                return Ok(Vec::new());
            }
            let list = self.site.list.filter(|_| self.site.search).ok_or(INVALID)?;
            list(self, Some(query.to_owned()), offset, limit).await
        })
    }

    fn recommendations(&self) -> Call<'_, Vec<Track>> {
        Box::pin(async move {
            let list = self.site.list.filter(|_| self.site.chart).ok_or(INVALID)?;
            list(self, None, 0, 20).await
        })
    }

    fn sources(&self, track: Track) -> Call<'_, Vec<AudioSource>> {
        Box::pin(async move {
            let url = self.original(&track)?;
            if self.site.playback != Playback::Full {
                return Err(UNAVAILABLE.into());
            }
            if self.id() == "promodj" {
                return super::promodj::sources(self, track, url).await;
            }
            let details = (self.site.load)(self, track, url).await?;
            let url = details.audio.ok_or(UNAVAILABLE)?;
            let raw = crate::network::stream_url(url.as_str())?.to_string();
            Ok(vec![AudioSource {
                playback: PlaybackSource::Direct(self.id(), raw),
                format: details.track.format,
                quality: details.track.quality,
                download: None,
            }])
        })
    }
}
