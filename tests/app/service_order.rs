use crate::app::{Bootstrap, Message, Model, Page};
use crate::plugins::providers::{MusicProvider, ProviderCapabilities, ProviderRegistry};
use crate::storage::Storage;
use std::sync::Arc;
use uikit::Task;

pub(crate) struct Service(pub(crate) &'static str, pub(crate) &'static str);
pub(crate) const EXTERNAL: Service = Service("links", "Links");

impl MusicProvider for Service {
    fn id(&self) -> &'static str {
        self.0
    }

    fn name(&self) -> &'static str {
        self.1
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            recommendations: self.0 != "hidden" && self.0 != EXTERNAL.0,
            external_link: self.0 == EXTERNAL.0,
            ..Default::default()
        }
    }
}

fn open(storage: Storage) -> (Model, Task<Message>) {
    let boot = Bootstrap::isolated(storage).unwrap();
    let (mut model, startup) = Arc::new(boot).start().unwrap();
    model.providers = ProviderRegistry::default();
    for service in [
        Service("a", "Музыка"),
        Service("b", "Bravo"),
        Service("c", "alpha"),
        Service("d", "звук"),
        Service("hidden", "Other"),
    ] {
        model.providers.register(service).unwrap();
    }
    model
        .providers
        .apply_disabled(&model.config.disabled_providers);
    (model, startup)
}

fn ids(model: &Model) -> Vec<&'static str> {
    model
        .sidebar_services()
        .into_iter()
        .map(|p| p.id())
        .collect()
}

#[tokio::test]
async fn services_sort_by_display_name_ignore_invalid_moves_and_reset() {
    let temp = tempfile::tempdir().unwrap();
    let (mut model, _startup) = open(Storage::at(temp.path().join("store")).unwrap());
    let alphabetic = ["c", "b", "d", "a"];
    assert_eq!(ids(&model), alphabetic);
    for (from, to) in [("a", "a"), ("a", "hidden"), ("missing", "b")] {
        let _ = model.update(Message::MoveService(from, to));
        assert!(model.config.service_order.is_empty());
    }
    let _ = model.update(Message::MoveService("c", "d"));
    assert_eq!(ids(&model), ["b", "d", "c", "a"]);
    let _ = model.update(Message::MoveService("a", "b"));
    assert_eq!(ids(&model), ["a", "b", "d", "c"]);
    let _ = model.update(Message::ResetServiceOrder);
    assert!(model.config.service_order.is_empty());
    assert_eq!(ids(&model), alphabetic);
}

#[tokio::test]
async fn disabled_service_recovers_its_custom_position_after_restart() {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let (mut model, _startup) = open(storage.clone());
    let _ = model.update(Message::MoveService("a", "b"));
    model.catalog.page = Page::Service("a");
    let _ = model.update(Message::Provider("a", false));
    assert!(model.catalog.page == Page::Home);
    assert_eq!(ids(&model), ["c", "b", "d"]);
    let _ = model.update(Message::MoveService("a", "c"));
    storage.save_config(&model.config).unwrap();
    let (mut restored, _startup) = open(storage);
    assert_eq!(ids(&restored), ["c", "b", "d"]);
    let _ = restored.update(Message::Provider("a", true));
    assert_eq!(ids(&restored), ["c", "a", "b", "d"]);
}

#[tokio::test]
async fn disabling_a_service_cancels_pending_navigation_to_it() {
    let temp = tempfile::tempdir().unwrap();
    let (mut model, _startup) = open(Storage::at(temp.path().join("store")).unwrap());
    let _ = model.update(Message::Navigate(Page::Service("a")));
    assert!(matches!(
        model.catalog.pending_page,
        Some(Page::Service("a"))
    ));
    let _ = model.update(Message::Provider("a", false));
    assert!(model.catalog.pending_page.is_none());
    let _ = model.update(Message::ShowLoading(model.catalog.generation));
    assert!(model.catalog.page == Page::Home);
}

#[tokio::test]
async fn disabling_the_open_service_also_clears_it_during_a_page_change() {
    let temp = tempfile::tempdir().unwrap();
    let (mut model, _startup) = open(Storage::at(temp.path().join("store")).unwrap());
    model.catalog.page = Page::PublicPlaylist("a", "mix".into());
    let _ = model.update(Message::Navigate(Page::Service("b")));
    let _ = model.update(Message::Provider("a", false));
    assert!(model.catalog.page == Page::Home);
}
