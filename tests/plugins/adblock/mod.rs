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
async fn expired_lists_are_enforced_while_their_replacements_are_unavailable() {
    use std::time::{Duration, SystemTime};
    use tokio::time::timeout;

    struct Stalled(tokio::sync::mpsc::UnboundedSender<()>);
    impl Resolve for Stalled {
        fn resolve(&self, _: Name) -> Resolving {
            self.0.send(()).unwrap();
            Box::pin(std::future::pending())
        }
    }

    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().to_owned()).unwrap();
    std::fs::create_dir(storage.root.join("filters")).unwrap();
    for (name, host) in [
        ("easylist", "ads.example"),
        ("easyprivacy", "tracker.example"),
    ] {
        let path = storage.resolve(&format!("filters/{name}.txt")).unwrap();
        let rule = format!("[Adblock Plus 2.0]\n! {}\n||{host}^\n", "x".repeat(1024));
        std::fs::write(&path, rule).unwrap();
        std::fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(86_400))
            .unwrap();
    }
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let client = reqwest::Client::builder()
        .no_proxy()
        .dns_resolver(Stalled(tx))
        .build()
        .unwrap();
    let plugin = AdBlock::new(storage, client);
    timeout(Duration::from_secs(3), async {
        let (a, b) = tokio::join!(plugin.refresh(false), plugin.refresh(false));
        a.unwrap();
        b.unwrap();
        rx.recv().await.unwrap();
    })
    .await
    .unwrap();
    assert_eq!(plugin.refresh(false).now_or_never(), Some(Ok(())));
    assert!(plugin.refresh(true).now_or_never().is_none());
    for url in [
        "https://ads.example/ad.mp3",
        "https://tracker.example/ad.mp3",
    ] {
        assert!(plugin.blocked("test", url, url, "media"));
    }
}

#[tokio::test]
async fn media_waits_only_for_initial_rules_while_a_refresh_is_running() {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().to_owned()).unwrap();
    let plugin = AdBlock::new(storage, crate::network::client().unwrap());
    let guard = plugin.refresh.lock().await;
    assert!(plugin.refresh(false).now_or_never().is_none());
    drop(guard);
    *plugin.engine.write().unwrap() = Some(adblock::Engine::default());
    let _guard = plugin.refresh.lock().await;
    assert_eq!(plugin.refresh(false).now_or_never(), Some(Ok(())));
    assert!(plugin.refresh(true).now_or_never().is_none());
}

#[tokio::test]
async fn cached_rules_filter_offline_and_respect_per_provider_policy() {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().to_owned()).unwrap();
    let header = format!("[Adblock Plus 2.0]\n! {}\n", "x".repeat(1024));
    std::fs::create_dir(storage.root.join("filters")).unwrap();
    std::fs::write(
        storage.resolve("filters/easylist.txt").unwrap(),
        format!("{header}audio.example##.advert\n##.sponsored\n###promotion\n||ads.example^\n"),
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
    let page = "https://audio.example/";
    let plugin = AdBlock::new(storage, client);
    plugin.refresh(false).await.unwrap();
    {
        let rules = plugin.rules();
        let compiled = rules.as_ref().unwrap();
        assert!(
            compiled
                .url_cosmetic_resources(page)
                .hide_selectors
                .is_empty()
        );
        assert!(
            compiled
                .hidden_class_id_selectors(["sponsored"], ["promotion"], &Default::default())
                .is_empty()
        );
    }
    let engine = Filters::default().with(plugin);
    let ads = "https://ads.example/ad.mp3";
    let tracker = "https://tracker.example/play.mp3";
    assert!(engine.blocked("a", tracker, page, "media"));
    assert!(engine.blocked("a", ads, page, "media"));
    assert!(!engine.blocked("a", page, page, "media"));
    engine.set_enabled("a", false);
    assert!(!engine.blocked("a", tracker, page, "media"));
    assert!(!engine.blocked("a", ads, page, "media"));
    assert!(engine.blocked("b", tracker, page, "media"));
    assert!(engine.force_refresh().await.is_err());
    assert!(engine.blocked("b", tracker, page, "media"));
    assert!(engine.blocked("b", ads, page, "media"));
}
