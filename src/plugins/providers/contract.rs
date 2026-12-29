use crate::core::{PlaybackSource, Track};
use crate::i18n::Language;
use reqwest::Url;
use std::{future::Future, pin::Pin};
use tokio::sync::broadcast;

pub type Call<'a, T> = Pin<Box<dyn Future<Output = Result<T, String>> + Send + 'a>>;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum CatalogKind {
    Artist,
    Album,
}

/// IDs are opaque and scoped to one provider and kind. Links may lack display text.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CatalogItem {
    pub kind: CatalogKind,
    pub id: String,
    pub title: String,
    pub subtitle: String,
    /// Release year of an album, when the service reports it.
    pub year: Option<u16>,
}

#[derive(Clone, Debug, Default)]
pub struct CatalogPage {
    pub title: String,
    pub subtitle: String,
    pub items: Vec<CatalogItem>,
    pub tracks: Vec<Track>,
}

/// Everything a service offers by one artist, without repeated recordings.
#[derive(Clone, Debug, Default)]
pub struct ArtistTracks {
    pub tracks: Vec<Track>,
    /// Releases that could not be read.
    pub skipped: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ProviderBadge<'a> {
    pub name: &'a str,
    pub label: &'a str,
    pub icon: Option<char>,
    /// sRGB accent. The view adapts it to the active theme.
    pub accent: Option<[u8; 3]>,
}

impl ProviderBadge<'static> {
    pub(super) fn branded(
        service: &dyn MusicProvider,
        label: &'static str,
        accent: [u8; 3],
    ) -> Self {
        Self {
            name: service.name(),
            label,
            icon: service.icon(),
            accent: Some(accent),
        }
    }
}

#[derive(Clone, Copy, Default, Debug)]
pub struct ProviderCapabilities {
    pub external_link: bool,
    /// Generic file links are matched after service-specific links.
    pub file_links: bool,
    pub temporary_urls: bool,
    pub search: bool,
    pub artists: bool,
    pub albums: bool,
    pub recommendations: bool,
    pub metadata: bool,
    pub library: bool,
    pub favorites: bool,
    pub playlists: bool,
    pub playback: bool,
    pub download: bool,
    /// `artist_tracks` can collect a complete artist for downloading.
    pub artist_downloads: bool,
    pub events: bool,
    pub filtering: bool,
}

impl ProviderCapabilities {
    pub fn supports(self, kind: CatalogKind) -> bool {
        match kind {
            CatalogKind::Artist => self.artists,
            CatalogKind::Album => self.albums,
        }
    }
}

#[derive(Clone, Debug)]
pub enum ProviderEvent {
    LibraryChanged,
}

#[derive(Clone)]
pub struct AudioSource {
    pub playback: PlaybackSource,
    pub format: String,
    pub quality: String,
    pub download: Option<String>,
}

impl std::fmt::Debug for AudioSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AudioSource")
            .field("playback", &self.playback)
            .field("format", &self.format)
            .field("quality", &self.quality)
            .field("downloadable", &self.download.is_some())
            .finish()
    }
}

fn unsupported<T>() -> Call<'static, T> {
    Box::pin(async { Err("Операция недоступна у провайдера".into()) })
}

/// Why a service with a valid sign-in kept a recording to itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// This account cannot play outside the service's own apps.
    Account,
    /// The account has played before, so the refusal should pass.
    Now,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaybackAccess {
    /// Nothing certain, or nothing new to report.
    Unknown,
    Open,
    Closed,
}

pub trait ProviderAccount: Send + Sync {
    #[cfg(feature = "desktop")]
    fn remember(&self, grant: crate::storage::AccountGrant) -> Call<'static, ()>;
    #[cfg(feature = "desktop")]
    fn restore(&self, grant: crate::storage::AccountGrant) -> Call<'static, ()>;
    fn browser_sign_in(&self) -> bool {
        false
    }
    fn signed_in(&self) -> bool;
    fn open_oauth(&self) -> Call<'static, ()>;
    fn sign_in(&self, token: String) -> Call<'static, ()>;
    fn sign_in_localized(&self, token: String, _language: Language) -> Call<'static, ()> {
        self.sign_in(token)
    }
    fn sign_out(&self);
    /// Why the latest attempt to play this recording failed, if the service refused it.
    fn refusal(&self, _track: &Track) -> Option<Refusal> {
        None
    }
    /// The sign-in is valid, but the service does not let this account play.
    fn playback_closed(&self) -> bool {
        false
    }
    /// Check playback without starting it. An automatic check reports a closed account
    /// only once. Asking `again` discards the previous verdict and always reports.
    fn check_playback(&self, _again: bool) -> Option<Call<'static, PlaybackAccess>> {
        None
    }
    fn open_refusal_help(&self) -> Call<'static, ()> {
        unsupported()
    }
}

pub trait MusicProvider: Send + Sync {
    fn account(&self) -> Option<&dyn ProviderAccount> {
        None
    }
    fn id(&self) -> &'static str;
    fn name(&self) -> &'static str;
    fn capabilities(&self) -> ProviderCapabilities;
    fn description(&self) -> &'static str {
        if self.capabilities().file_links {
            "Аудиофайлы по ссылкам HTTPS"
        } else {
            "Поиск, подборки и плейлисты"
        }
    }
    fn icon(&self) -> Option<char> {
        None
    }
    /// Local identity for the catalog, including artists and albums without a track.
    fn service_badge(&self) -> ProviderBadge<'static> {
        ProviderBadge {
            name: self.name(),
            label: self.name(),
            icon: self.icon(),
            accent: None,
        }
    }
    /// Also used for saved tracks of disabled services.
    fn badge<'a>(&'a self, _track: &'a Track) -> ProviderBadge<'a> {
        self.service_badge()
    }
    fn track_link(&self, _url: &Url) -> Result<Option<Track>, String> {
        Ok(None)
    }
    fn playlist_link(&self, _url: &Url) -> Option<String> {
        None
    }
    fn catalog_link(&self, _url: &Url) -> Option<CatalogItem> {
        None
    }
    /// Old bookmarks may represent an entire collection in a track row.
    fn collection_link(&self, _track: &Track) -> Option<Url> {
        None
    }
    fn default_base_url(&self) -> Option<&'static str> {
        None
    }
    fn base_url(&self) -> Option<Url> {
        None
    }
    fn set_base_url(&self, _url: Url) -> Result<(), String> {
        Err("Провайдер не поддерживает смену адреса".into())
    }
    fn allows_artwork(&self, _url: &Url) -> bool {
        false
    }
    fn cover_url(&self, _source_id: &str, _large: bool) -> Option<String> {
        None
    }
    fn open_original(&self, _track: Track) -> Call<'_, ()> {
        unsupported()
    }
    fn search(&self, _query: String, _offset: usize, _limit: usize) -> Call<'_, Vec<Track>> {
        unsupported()
    }
    /// Artist search for Home, preferring recent releases when dates are available.
    fn discover(&self, artist: String, offset: usize, limit: usize) -> Call<'_, Vec<Track>> {
        self.search(artist, offset, limit)
    }
    fn search_catalog(
        &self,
        _kind: CatalogKind,
        _query: String,
        _offset: usize,
        _limit: usize,
    ) -> Call<'_, Vec<CatalogItem>> {
        unsupported()
    }
    /// Return the complete discography or album in service order, or fail explicitly.
    fn browse(&self, _item: CatalogItem) -> Call<'_, CatalogPage> {
        unsupported()
    }
    fn artist_tracks(&self, _id: String) -> Call<'_, ArtistTracks> {
        unsupported()
    }
    fn recommendations(&self) -> Call<'_, Vec<Track>> {
        unsupported()
    }
    fn metadata(&self, _id: String) -> Call<'_, Track> {
        unsupported()
    }
    fn library(&self, _offset: usize, _limit: usize) -> Call<'_, Vec<Track>> {
        unsupported()
    }
    fn favorites(&self) -> Call<'_, Vec<Track>> {
        unsupported()
    }
    fn favorite(&self, _id: String, _value: bool) -> Call<'_, ()> {
        unsupported()
    }
    fn playlist(&self, _id: String) -> Call<'_, Vec<Track>> {
        unsupported()
    }
    fn sources(&self, _track: Track) -> Call<'_, Vec<AudioSource>> {
        unsupported()
    }
    fn play(&self, track: Track) -> Call<'_, PlaybackSource> {
        Box::pin(async move {
            self.sources(track)
                .await?
                .into_iter()
                .next()
                .map(|s| s.playback)
                .ok_or_else(|| "Нет доступных источников".to_owned())
        })
    }
    fn downloads(&self, track: Track) -> Call<'_, Vec<AudioSource>> {
        if !self.capabilities().download {
            return unsupported();
        }
        Box::pin(async move {
            Ok(self
                .sources(track)
                .await?
                .into_iter()
                .filter(|s| s.download.is_some())
                .collect())
        })
    }
    fn subscribe(&self) -> Result<broadcast::Receiver<ProviderEvent>, String> {
        Err("Провайдер не отправляет события".into())
    }
    fn bookmark(&self, track: &Track) -> Track {
        track.clone()
    }
}
