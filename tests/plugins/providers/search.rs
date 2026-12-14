use super::{Client, MAX_RESULTS, Results, Search};
use serde_json::{Value, json};

fn row(index: usize) -> Value {
    json!({"videoRenderer": {
        "videoId": format!("{index:011}"),
        "title": {"simpleText":format!("Song {index}")},
        "shortBylineText": {"simpleText": "Artist"},
    }})
}

fn initial() -> Results {
    Results::parse(&json!({"contents":{"twoColumnSearchResultsRenderer":{"primaryContents":{
        "sectionListRenderer":{"contents":[{"itemSectionRenderer":{"contents":[row(1),row(2)]}}]}
    }}}}))
    .unwrap()
}

#[test]
fn subsequent_pages_preserve_order_skip_duplicates_and_limit_memory() {
    let mut items = initial();
    items
        .extend(&[json!({"itemSectionRenderer":{"contents":[row(2), row(3)]}})])
        .unwrap();
    assert_eq!(items.tracks.len(), 3);
    assert_eq!(items.tracks[2].title, "Song 3");
    items
        .extend(&(4..500).map(row).collect::<Vec<_>>())
        .unwrap();
    assert_eq!(items.tracks.len(), MAX_RESULTS);
    assert_eq!(items.tracks.last().unwrap().title, "Song 200");
}

#[tokio::test]
async fn later_offsets_reuse_results_from_the_same_page_without_a_request() {
    let cache = Search::default();
    *cache.0.lock().unwrap() = Some(("query".into(), initial()));
    let tracks = cache.find(&Client::new(), "query", 1, 1).await.unwrap();
    assert_eq!(tracks.len(), 1);
    assert_eq!(tracks[0].title, "Song 2");
    assert!(cache.0.lock().unwrap().is_none());
}
