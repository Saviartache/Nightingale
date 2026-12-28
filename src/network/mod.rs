mod body;
mod client;
mod filters;
#[cfg(any(feature = "adblock", feature = "youtube"))]
pub(crate) mod gzip;
mod policy;
mod request;

pub use body::{BodyError, read_body};
pub use client::client;
#[cfg(feature = "desktop")]
pub(crate) use client::update_client;
pub use filters::{Filters, RequestFilter};
pub(crate) use policy::stream_url;
pub use policy::{PublicResolver, public_url};
pub(crate) use request::{get, strong_etag};
