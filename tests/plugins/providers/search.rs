use super::super::Songs;
use super::*;

fn row(index: usize) -> Value {
    let id = format!("{index:011}");
    let credit = |text, page| {
        json!({"text":text, "navigationEndpoint":{"browseEndpoint":{
            "browseEndpointContextSupportedConfigs":{"browseEndpointContextMusicConfig":{
                "pageType":page
            }}
        }}})
    };
    let title = json!({"text":format!("Song {index}"),"navigationEndpoint":{"watchEndpoint":{
        "videoId":id, "watchEndpointMusicSupportedConfigs":{"watchEndpointMusicConfig":{
            "musicVideoType":"MUSIC_VIDEO_TYPE_ATV"
        }}
    }}});
    let info = json!([
        credit("A", "MUSIC_PAGE_TYPE_ARTIST"), {"text":" и "},
        credit("B", "MUSIC_PAGE_TYPE_ARTIST"), {"text":" • "},
        credit("Album", "MUSIC_PAGE_TYPE_ALBUM"), {"text":" • "}, {"text":"3:05"}
    ]);
    let columns = [json!([title]), info]
        .map(|runs| json!({"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":runs}}}));
    json!({"musicResponsiveListItemRenderer":{
        "playlistItemData":{"videoId":id}, "flexColumns":columns
    }})
}

fn initial() -> Results<Songs> {
    let data = json!({"contents":{"tabbedSearchResultsRenderer":{"tabs":[{"tabRenderer":{
        "content":{"sectionListRenderer":{"contents":[{"musicShelfRenderer":{
            "contents":[{"adSlotRenderer":row(3)},row(1),row(1),row(2)]
        }}]}}
    }}]}}});
    Results::parse(Songs, "query", &data).unwrap()
}

#[test]
fn only_recordings_with_matching_ids_are_searchable() {
    let items = initial().items;
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].title, "Song 1");
    assert_eq!(items[0].artist, "A, B");
    assert_eq!(items[0].album, "Album");
    assert_eq!(items[0].duration_ms, 185_000);
    assert!(Results::parse(Songs, "query", &Value::Null).is_err());
    let regular = json!({"videoRenderer":{"videoId":"abcdefghijk"}});
    assert!(Songs.parse(&regular).is_none());
    for kind in [
        "MUSIC_VIDEO_TYPE_OMV",
        "MUSIC_VIDEO_TYPE_UGC",
        "MUSIC_VIDEO_TYPE_PODCAST_EPISODE",
        "",
    ] {
        let mut video = row(1);
        let column = &mut video["musicResponsiveListItemRenderer"]["flexColumns"][0];
        let title = &mut column["musicResponsiveListItemFlexColumnRenderer"]["text"]["runs"][0];
        let watch = &mut title["navigationEndpoint"]["watchEndpoint"];
        watch["watchEndpointMusicSupportedConfigs"]["watchEndpointMusicConfig"]["musicVideoType"] =
            kind.into();
        assert!(Songs.parse(&video).is_none());
    }
    let mut invalid = row(1);
    invalid["musicResponsiveListItemRenderer"]["playlistItemData"]["videoId"] =
        "abcdefghijk".into();
    assert!(Songs.parse(&invalid).is_none());
    let mut disabled = row(2);
    disabled["musicResponsiveListItemRenderer"]["isPlayable"] = false.into();
    assert!(Songs.parse(&disabled).is_none());
}

#[test]
fn subsequent_pages_preserve_order_skip_duplicates_and_limit_memory() {
    let mut items = initial();
    items.extend(&json!({"contents":[row(2), row(3)]})).unwrap();
    assert_eq!(items.items.len(), 3);
    assert_eq!(items.items[2].title, "Song 3");
    let page = (4..500).map(row).collect::<Vec<_>>();
    items.extend(&json!({"contents":page})).unwrap();
    assert_eq!(items.items.len(), LIMIT);
    assert_eq!(items.items.last().unwrap().title, "Song 200");
}

#[tokio::test]
async fn later_offsets_reuse_results_from_the_same_page_without_a_request() {
    let cache = Search::default();
    let client = Client::new();
    *cache.0.lock().unwrap() = Some(initial());
    let tracks = cache.find(&client, Songs, "query", 1, 1).await.unwrap();
    assert_eq!(tracks.len(), 1);
    assert_eq!(tracks[0].title, "Song 2");
    assert!(cache.0.lock().unwrap().is_none());
    *cache.0.lock().unwrap() = Some(initial());
    let end = cache.find(&client, Songs, "query", 3, 10).await.unwrap();
    assert!(end.is_empty());
}
