mod filters;
#[cfg(any(feature = "adblock", feature = "youtube"))]
pub(crate) mod gzip;
mod policy;

pub use filters::{Filters, RequestFilter};
pub(crate) use policy::stream_url;
pub use policy::{PublicResolver, public_url};

use reqwest::{Method, RequestBuilder, Response, StatusCode, header};
use std::sync::Arc;
use std::time::Duration;

pub fn client() -> Result<reqwest::Client, String> {
    build_client(PublicResolver).map_err(|e| e.to_string())
}

#[cfg(feature = "desktop")]
pub(crate) fn update_client() -> reqwest::Result<reqwest::Client> {
    build_client(policy::UpdateResolver)
}

fn build_client(
    resolver: impl reqwest::dns::Resolve + 'static,
) -> reqwest::Result<reqwest::Client> {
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

#[cfg(test)]
#[path = "../../tests/network/retry.rs"]
mod retry;

/// One retry before any response bytes have been handed to a consumer.
pub(crate) async fn get(request: RequestBuilder) -> reqwest::Result<Response> {
    let (client, request) = request.build_split();
    let request = request?;
    let read = matches!(*request.method(), Method::GET | Method::HEAD);
    let retry = request.try_clone();
    let result = client.execute(request).await;
    let transient = match &result {
        Err(error) => error.is_connect() || (read && error.is_timeout()),
        Ok(response) => {
            read && matches!(
                response.status(),
                StatusCode::BAD_GATEWAY
                    | StatusCode::SERVICE_UNAVAILABLE
                    | StatusCode::GATEWAY_TIMEOUT
            ) && !response.headers().contains_key(header::RETRY_AFTER)
        }
    };
    if transient && let Some(request) = retry {
        drop(result);
        tokio::time::sleep(Duration::from_millis(350)).await;
        return client.execute(request).await;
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
