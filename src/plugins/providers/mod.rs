#[cfg(feature = "archive")]
mod archive;
#[cfg(feature = "audius")]
mod audius;
mod contract;
mod direct;
#[cfg(feature = "hitmo")]
mod hitmo;
mod local;
#[cfg(any(feature = "spotify", all(feature = "desktop", feature = "yandex")))]
mod pkce;
mod registry;
#[cfg(feature = "services")]
mod services;
#[cfg(feature = "soundcloud")]
mod soundcloud;
#[cfg(feature = "spotify")]
mod spotify;
#[cfg(any(
    feature = "archive",
    feature = "audius",
    feature = "services",
    feature = "soundcloud",
    feature = "spotify",
    feature = "yandex",
    feature = "zaycev"
))]
mod web;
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
use crate::database::Database;
#[cfg(feature = "archive")]
pub use archive::ArchiveProvider;
#[cfg(feature = "audius")]
pub use audius::AudiusProvider;
pub use contract::{
    AudioSource, Call, CatalogItem, CatalogKind, CatalogPage, MusicProvider, ProviderAccount,
    ProviderBadge, ProviderCapabilities, ProviderEvent,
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

pub fn builtins(db: Database, client: reqwest::Client) -> Result<ProviderRegistry, String> {
    let mut providers = ProviderRegistry::default();
    providers.register(LocalLibraryProvider::new(db))?;
    providers.register(DirectProvider)?;
    #[cfg(feature = "services")]
    services::register(&mut providers, &client)?;
    #[cfg(feature = "hitmo")]
    providers.register(HitmoProvider::new(client.clone()))?;
    #[cfg(feature = "yandex")]
    providers.register(YandexMusicProvider::new(client.clone()))?;
    #[cfg(feature = "archive")]
    providers.register(ArchiveProvider::new(client.clone()))?;
    #[cfg(feature = "audius")]
    providers.register(AudiusProvider::new(client.clone()))?;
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
