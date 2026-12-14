use super::AdBlock;
use crate::network::{Filters, RequestFilter};
use crate::storage::Storage;
use futures::FutureExt;
use reqwest::dns::{Name, Resolve, Resolving};

struct Offline;

impl Resolve for Offline {
    fn resolve(&self, _: Name) -> Resolving {
        Box::pin(async { Err("offline".into()) })
    }
}

#[tokio::test]
async fn media_waits_only_for_initial_rules_while_a_refresh_is_running() {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().to_owned()).unwrap();
    let mut plugin = AdBlock::new(storage, crate::network::client().unwrap());
    let guard = plugin.refresh.lock().await;
    assert!(plugin.refresh(false).now_or_never().is_none());
    drop(guard);
    *plugin.engine.get_mut().unwrap() = Some(adblock::Engine::default());
    let _guard = plugin.refresh.lock().await;
    assert_eq!(plugin.refresh(false).now_or_never(), Some(Ok(())));
    assert!(plugin.refresh(true).now_or_never().is_none());
}

#[tokio::test]
async fn cached_rules_filter_offline_and_respect_per_provider_policy() {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().to_owned()).unwrap();
    let header = format!("[Adblock Plus 2.0]\n! {}\n", "x".repeat(1024));
    std::fs::write(
        storage.resolve("filters/easylist.txt").unwrap(),
        format!("{header}audio.example##.advert\n##.sponsored\n"),
    )
    .unwrap();
    std::fs::write(
        storage.resolve("filters/easyprivacy.txt").unwrap(),
        format!("{header}||tracker.example^\n"),
    )
    .unwrap();
    let client = reqwest::Client::builder()
        .no_proxy()
        .dns_resolver(Offline)
        .build()
        .unwrap();
    let engine = Filters::default().with(AdBlock::new(storage, client));
    engine.refresh().await.unwrap();
    let page = "https://audio.example/";
    let tracker = "https://tracker.example/play.mp3";
    assert!(engine.blocked("a", tracker, page, "media"));
    assert!(!engine.blocked("a", page, page, "media"));
    assert_eq!(engine.selectors("a", page), [".advert"]);
    assert_eq!(
        engine.dom_selectors("a", page, &["sponsored"], &[]),
        [".advert", ".sponsored"]
    );
    engine.set_enabled("a", false);
    assert!(!engine.blocked("a", tracker, page, "media"));
    assert!(engine.selectors("a", page).is_empty());
    assert!(engine.blocked("b", tracker, page, "media"));
    assert!(engine.force_refresh().await.is_err());
    assert!(engine.blocked("b", tracker, page, "media"));
}
