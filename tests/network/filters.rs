use super::{Filters, RequestFilter};
use futures::future::BoxFuture;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Rule {
    host: &'static str,
    updates: Arc<AtomicUsize>,
    unavailable: bool,
}

impl RequestFilter for Rule {
    fn refresh(&self, force: bool) -> BoxFuture<'_, Result<(), String>> {
        Box::pin(async move {
            self.updates
                .fetch_add(if force { 2 } else { 1 }, Ordering::Relaxed);
            if self.unavailable {
                return Err("unavailable".into());
            }
            Ok(())
        })
    }

    fn blocked(&self, _provider: &str, url: &str, _source: &str, kind: &str) -> bool {
        kind == "media" && url == self.host
    }
}

#[tokio::test]
async fn empty_pipeline_is_inert() {
    let filters = Filters::default();
    assert!(!filters.enabled("direct"));
    filters.refresh().await.unwrap();
    assert!(!filters.blocked("direct", "https://audio.example", "", "media"));
}

#[tokio::test]
async fn first_enabled_service_prepares_shared_filters_only_once() {
    let updates = Arc::new(AtomicUsize::new(0));
    let filters = Filters::default().with(Rule {
        host: "https://ads.example",
        updates: updates.clone(),
        unavailable: false,
    });
    filters.set_enabled("off", false);
    filters.prepare("off");
    tokio::task::yield_now().await;
    assert_eq!(updates.load(Ordering::Relaxed), 0);
    filters.prepare("a");
    filters.clone().prepare("b");
    tokio::task::yield_now().await;
    filters.prepare("a");
    tokio::task::yield_now().await;
    assert_eq!(updates.load(Ordering::Relaxed), 1);
    filters.force_refresh().await.unwrap();
    assert_eq!(updates.load(Ordering::Relaxed), 3);
}

#[tokio::test]
async fn independent_filters_share_policy_and_refresh_after_errors() {
    let updates = Arc::new(AtomicUsize::new(0));
    let rule = |host, unavailable| Rule {
        host,
        updates: updates.clone(),
        unavailable,
    };
    let first = "https://ads.example";
    let second = "https://metrics.example";
    let filters = Filters::default()
        .with(rule(first, true))
        .with(rule(second, false));
    let consumer = filters.clone();
    assert!(filters.refresh().await.is_err());
    assert_eq!(updates.load(Ordering::Relaxed), 2);
    assert!(consumer.force_refresh().await.is_err());
    assert_eq!(updates.load(Ordering::Relaxed), 6);
    assert!(consumer.blocked("a", first, "", "media"));
    assert!(consumer.blocked("a", second, "", "media"));
    assert!(!consumer.blocked("a", second, "", "image"));
    filters.set_enabled("a", false);
    assert!(!consumer.enabled("a"));
    assert!(!consumer.blocked("a", first, "", "media"));
    assert!(consumer.blocked("b", first, "", "media"));
    consumer.set_enabled("a", true);
    assert!(filters.blocked("a", first, "", "media"));
}
