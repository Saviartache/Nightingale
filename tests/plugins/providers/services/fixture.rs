use super::{Client, Provider, Site};

pub(super) fn provider(site: &'static Site) -> Provider {
    Provider {
        site,
        client: Client::new(),
        results: Default::default(),
    }
}
