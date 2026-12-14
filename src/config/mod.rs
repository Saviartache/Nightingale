pub(crate) mod network;

#[cfg(feature = "catalog")]
pub const LOCAL_LIBRARY: &str = "local";
#[cfg(feature = "catalog")]
pub(crate) const DIRECT_LINK: &str = "direct";
