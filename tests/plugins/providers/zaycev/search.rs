use super::*;
use crate::plugins::providers::MusicProvider;
use serde_json::json;

#[test]
fn normalized_search_keys_are_taken_from_the_response() {
    let mut state = json!({
        "search":{"query":"Кино", "popularInSearch":false},
        "playlist":{
            "status":{"search_kino":{"limit":20,"page":2,"pagesCount":2}},
            "trackIds":{"history":[],"search_kino":[501]},
            "info":{"501":{"track":"Лето","artistName":"Кино","duration":"02:17"}}
        }
    });
    let site = super::super::tests::provider().site();
    let (items, more) = results(&site, &state, 2).unwrap();
    assert_eq!(items[0].title, "Лето");
    assert!(!more);
    assert!(results(&site, &state, 1).is_err());
    state["search"]["popularInSearch"] = json!(true);
    assert_eq!(results(&site, &state, 2).unwrap(), (Vec::new(), false));
}

#[tokio::test]
async fn pagination_uses_a_single_origin_and_a_bounded_cache() {
    let provider = super::super::tests::provider();
    let site = provider.site();
    let page = Page {
        query: "test".into(),
        number: 1,
        created: Instant::now(),
        items: (1..=20)
            .map(|id| super::super::links::track(id, id.to_string()))
            .collect(),
        more: false,
    };
    *site.search.0.lock().unwrap() = Some(Arc::new(page));
    let items = site.search("test", 10, usize::MAX).await.unwrap();
    assert_eq!(items.len(), 10);
    assert_eq!(items[0].source_id, "11");
    assert_eq!(items[9].source_id, "20");
    provider
        .set_base_url(Url::parse("https://music.example.org").unwrap())
        .unwrap();
    assert!(provider.site().search.0.lock().unwrap().is_none());
    assert_eq!(
        site.original(101).as_str(),
        "https://zaycev.net/pages/1/101.shtml"
    );
    assert_eq!(
        provider.site().original(101).as_str(),
        "https://music.example.org/pages/1/101.shtml"
    );
}
