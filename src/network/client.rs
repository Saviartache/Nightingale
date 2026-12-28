use super::policy::PublicResolver;
#[cfg(feature = "desktop")]
use super::policy::UpdateResolver;
use std::sync::Arc;
use std::time::Duration;

pub fn client() -> Result<reqwest::Client, String> {
    build(PublicResolver).map_err(|e| e.to_string())
}

#[cfg(feature = "desktop")]
pub(crate) fn update_client() -> reqwest::Result<reqwest::Client> {
    build(UpdateResolver)
}

fn build(resolver: impl reqwest::dns::Resolve + 'static) -> reqwest::Result<reqwest::Client> {
    reqwest::Client::builder()
        .user_agent(concat!("Nightingale/", env!("CARGO_PKG_VERSION")))
        .https_only(true)
        .no_proxy()
        .dns_resolver(Arc::new(resolver))
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(8))
        .read_timeout(Duration::from_secs(20))
        .pool_max_idle_per_host(4)
        .build()
}
