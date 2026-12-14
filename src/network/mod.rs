mod filters;
mod policy;

pub use filters::{Filters, RequestFilter};
pub(crate) use policy::stream_url;
pub use policy::{PublicResolver, public_url};

use reqwest::{RequestBuilder, Response};
use std::sync::Arc;
use std::time::Duration;

pub fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent(concat!("Nightingale/", env!("CARGO_PKG_VERSION")))
        .https_only(true)
        .no_proxy()
        .dns_resolver(Arc::new(PublicResolver))
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(8))
        .read_timeout(Duration::from_secs(20))
        .pool_max_idle_per_host(4)
        .build()
        .map_err(|e| e.to_string())
}

/// Retry one transient connection failure, never an HTTP rejection or a partial body.
pub(crate) async fn get(request: RequestBuilder) -> reqwest::Result<Response> {
    let retry = request.try_clone();
    let result = request.send().await;
    if let Err(error) = &result
        && (error.is_timeout() || error.is_connect())
        && let Some(request) = retry
    {
        tokio::time::sleep(Duration::from_millis(350)).await;
        return request.send().await;
    }
    result
}

pub(crate) fn strong_etag(tag: &str) -> bool {
    (2..=512).contains(&tag.len())
        && tag.starts_with('"')
        && tag.ends_with('"')
        && tag.as_bytes()[1..tag.len() - 1]
            .iter()
            .all(|b| matches!(b, b'!' | b'#'..=b'~'))
}
