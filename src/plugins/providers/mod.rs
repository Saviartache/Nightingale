mod contract;
mod direct;
#[cfg(feature = "hitmo")]
mod hitmo;
mod local;
#[cfg(any(feature = "spotify", all(feature = "desktop", feature = "yandex")))]
mod pkce;
mod registry;
#[cfg(any(
    feature = "hitmo",
    feature = "soundcloud",
    feature = "spotify",
    feature = "yandex"
))]
mod release;
#[cfg(feature = "soundcloud")]
mod soundcloud;
#[cfg(feature = "spotify")]
mod spotify;
#[cfg(any(
    feature = "desktop",
    feature = "soundcloud",
    feature = "spotify",
    feature = "yandex",
    feature = "zaycev"
))]
pub(crate) mod web;
#[cfg(feature = "yandex")]
mod yandex;
#[cfg(feature = "youtube")]
mod youtube;
#[cfg(feature = "zaycev")]
mod zaycev;

#[cfg(test)]
#[path = "../../../tests/plugins/providers/mod.rs"]
mod tests;

pub use crate::config::LOCAL_LIBRARY;
use crate::core::Track;
use crate::database::Database;
pub use contract::{
    ArtistTracks, AudioSource, Call, CatalogItem, CatalogKind, CatalogPage, MusicProvider,
    PlaybackAccess, ProviderAccount, ProviderBadge, ProviderCapabilities, ProviderEvent, Refusal,
};
pub use direct::DirectProvider;
#[cfg(feature = "hitmo")]
pub use hitmo::HitmoProvider;
pub use local::LocalLibraryProvider;
pub use registry::{ProviderRegistry, validate_base_url};
#[cfg(feature = "soundcloud")]
pub use soundcloud::SoundCloudProvider;
#[cfg(feature = "spotify")]
pub use spotify::SpotifyProvider;
#[cfg(feature = "yandex")]
pub use yandex::YandexMusicProvider;
#[cfg(feature = "youtube")]
pub use youtube::YouTubeMusicProvider;
#[cfg(feature = "zaycev")]
pub use zaycev::ZaycevProvider;

pub(crate) fn valid_search_hit(track: &Track, provider: &str) -> bool {
    track.provider == provider
        && track.local_path.is_none()
        && [&track.id, &track.source_id, &track.title]
            .iter()
            .all(|s| !s.trim().is_empty() && s.len() <= 8192 && !s.contains('\0'))
        && track.artist.len() <= 4096
        && track.album.len() <= 4096
        && track.duration_ms <= i64::MAX as u64
        && track
            .artwork
            .as_ref()
            .is_none_or(|a| a.starts_with("https://"))
}

pub fn builtins(db: Database, client: reqwest::Client) -> Result<ProviderRegistry, String> {
    let mut providers = ProviderRegistry::default();
    providers.register(LocalLibraryProvider::new(db))?;
    providers.register(DirectProvider)?;
    #[cfg(feature = "hitmo")]
    providers.register(HitmoProvider::new(client.clone()))?;
    #[cfg(feature = "yandex")]
    providers.register(YandexMusicProvider::new(client.clone()))?;
    #[cfg(feature = "soundcloud")]
    providers.register(SoundCloudProvider::new(client.clone()))?;
    #[cfg(feature = "spotify")]
    providers.register(SpotifyProvider::new(client.clone()))?;
    #[cfg(feature = "zaycev")]
    providers.register(ZaycevProvider::new(client.clone()))?;
    #[cfg(feature = "youtube")]
    providers.register(YouTubeMusicProvider::new(client))?;
    #[cfg(not(feature = "youtube"))]
    drop(client);
    Ok(providers)
}
