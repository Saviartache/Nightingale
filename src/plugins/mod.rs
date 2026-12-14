use crate::{network::Filters, storage::Storage};

#[cfg(feature = "adblock")]
pub mod adblock;
#[cfg(feature = "catalog")]
pub mod providers;

pub fn filters(storage: &Storage, client: &reqwest::Client) -> Filters {
    let filters = Filters::default();
    #[cfg(feature = "adblock")]
    let filters = filters.with(adblock::AdBlock::new(storage.clone(), client.clone()));
    #[cfg(not(feature = "adblock"))]
    let _ = (storage, client);
    filters
}
