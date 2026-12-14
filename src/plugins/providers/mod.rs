mod contract;
mod direct;
mod local;
mod registry;
#[cfg(feature = "youtube")]
mod youtube;

#[cfg(test)]
#[path = "../../../tests/plugins/providers/mod.rs"]
mod tests;

pub use crate::config::LOCAL_LIBRARY;
use crate::database::Database;
pub use contract::{AudioSource, Call, MusicProvider, ProviderCapabilities, ProviderEvent};
pub use direct::DirectProvider;
pub use local::LocalLibraryProvider;
pub use registry::ProviderRegistry;
#[cfg(feature = "youtube")]
pub use youtube::YouTubeMusicProvider;
#[cfg(all(feature = "desktop", feature = "youtube"))]
pub(crate) use youtube::{embed, video};

pub fn builtins(db: Database, client: reqwest::Client) -> Result<ProviderRegistry, String> {
    let mut providers = ProviderRegistry::default();
    providers.register(LocalLibraryProvider::new(db))?;
    providers.register(DirectProvider)?;
    #[cfg(feature = "youtube")]
    providers.register(YouTubeMusicProvider::new(client))?;
    #[cfg(not(feature = "youtube"))]
    drop(client);
    Ok(providers)
}
