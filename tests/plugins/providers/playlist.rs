use super::{Client, Playlist, Track, continuation};
use serde_json::{Value, json};

const ID: &str = "PL_1AbC-abc";
const VERSION: &str = "2.20261210.10.00";

fn parse(data: &Value, id: &str) -> Result<Vec<Track>, String> {
    Playlist::first(data, id)?.finish()
}

fn video(id: &str, playable: bool) -> Value {
    json!({"playlistVideoRenderer":{
        "videoId":id, "isPlayable":playable, "title":{"simpleText":"Title"},
        "shortBylineText":{"runs":[{"text":"Artist"}]},
        "lengthSeconds":"187",
        "thumbnail":{"thumbnails":[{"url":"https://i.ytimg.com/vi/abcdefghijk/hqdefault.jpg"}]}
    }})
}

fn page(items: Vec<Value>) -> Value {
    let list = json!({"playlistVideoListRenderer":{"contents":items}});
    let section = json!({"itemSectionRenderer":{"contents":[list]}});
    let tab = json!({"tabRenderer":{"content":{"sectionListRenderer":{"contents":[section]}}}});
    json!({
        "header":{"playlistHeaderRenderer":{"playlistId":ID, "privacy":"PUBLIC"}},
        "contents":{"twoColumnBrowseResultsRenderer":{"tabs":[tab]}}
    })
}

#[test]
fn preserves_order_and_repeats_and_skips_unavailable_videos() {
    let data = page(vec![
        video("abcdefghijk", true),
        video("unavailable", false),
        video("ABCDEFGHIJK", true),
        video("abcdefghijk", true),
    ]);
    let tracks = parse(&data, ID).unwrap();
    assert_eq!(tracks.len(), 3);
    assert_eq!(tracks[0].artist, "Artist");
    assert_eq!(tracks[0].duration_ms, 187_000);
    assert!(tracks[0].artwork.is_some());
    assert_eq!(tracks[0].id, "youtube:abcdefghijk");
    assert_eq!(tracks[1].source_id, "ABCDEFGHIJK");
    assert_eq!(tracks[2], tracks[0]);
}

#[test]
fn rejects_unknown_private_empty_or_incomplete_lists() {
    assert!(parse(&Value::Null, ID).is_err());
    assert!(parse(&page(vec![]), ID).is_err());
    let entry = video("abcdefghijk", true);
    let mut hidden = page(vec![entry.clone()]);
    assert!(parse(&hidden, "unrelated").is_err());
    hidden["header"]["playlistHeaderRenderer"]["privacy"] = "PRIVATE".into();
    assert!(parse(&hidden, ID).is_err());
    let partial = page(vec![entry, json!({"continuationItemRenderer":{}})]);
    assert!(parse(&partial, ID).is_err());
}

fn lockup(id: &str) -> Value {
    let rows = json!([{"metadataParts":[{"text":{"content":"Artist"}}]}]);
    let badge = json!({"thumbnailBadgeViewModel":{"text":"1:32"}});
    let overlay = json!({"thumbnailBottomOverlayViewModel":{"badges":[badge]}});
    json!({"lockupViewModel":{
        "contentId":id, "contentType":"LOCKUP_CONTENT_TYPE_VIDEO",
        "metadata":{"lockupMetadataViewModel":{
            "title":{"content":"Title"},
            "metadata":{"contentMetadataViewModel":{"metadataRows":rows}}
        }},
        "contentImage":{"thumbnailViewModel":{"overlays":[overlay]}}
    }})
}

fn marker(cursor: &str) -> Value {
    json!({"continuationItemViewModel":{
        "trigger":"CONTINUATION_TRIGGER_ON_ITEM_SHOWN",
        "continuationCommand":{"innertubeCommand":{
            "commandMetadata":{"webCommandMetadata":{
                "sendPost":true,"apiUrl":"/youtubei/v1/browse"
            }},
            "continuationCommand":{"token":cursor, "request":"CONTINUATION_REQUEST_TYPE_BROWSE"}
        }}
    }})
}

fn modern(rows: Vec<Value>) -> Value {
    let list = json!({"itemSectionRenderer":{"targetId":ID,"contents":rows}});
    let section = json!({"sectionListRenderer":{
        "targetId":format!("VL{ID}"), "contents":[list, marker("recommendations")]
    }});
    let tab = json!({"tabRenderer":{"content":section}});
    json!({
        "responseContext":{"serviceTrackingParams":[{"params":[{"key":"cver","value":VERSION}]}]},
        "header":{"pageHeaderRenderer":{}},
        "contents":{"twoColumnBrowseResultsRenderer":{"tabs":[tab]}}
    })
}

fn continuation_page(target: &str, rows: Vec<Value>) -> Value {
    json!({"onResponseReceivedActions":[{"appendContinuationItemsAction":{
        "targetId":target,"continuationItems":rows
    }}]})
}

#[test]
fn follows_the_playlist_cursor_only_and_preserves_repeats_between_pages() {
    let first = modern(vec![lockup("abcdefghijk"), marker("page-2")]);
    let mut list = Playlist::first(&first, ID).unwrap();
    let cursor = list.next.take().unwrap();
    assert_eq!(cursor, "page-2");
    let request = list
        .pages
        .request(&Client::new(), cursor)
        .unwrap()
        .build()
        .unwrap();
    assert_eq!(
        request.url().as_str(),
        "https://www.youtube.com/youtubei/v1/browse"
    );
    let body = request.body().unwrap().as_bytes().unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(body).unwrap(),
        json!({
            "context":{"client":{"clientName":"WEB","clientVersion":VERSION}},
            "continuation":"page-2"
        })
    );
    let next = continuation_page(ID, vec![lockup("ABCDEFGHIJK"), lockup("abcdefghijk")]);
    list.append(&continuation::items(next, Some(ID)).unwrap())
        .unwrap();
    let tracks = list.finish().unwrap();
    assert_eq!(tracks.len(), 3);
    assert_eq!(tracks[0].artist, "Artist");
    assert_eq!(tracks[0].duration_ms, 92_000);
    assert_eq!(tracks[1].source_id, "ABCDEFGHIJK");
    assert_eq!(tracks[0], tracks[2]);
}

#[test]
fn rejects_truncation_wrong_targets_and_cursor_loops() {
    let row = lockup("abcdefghijk");
    let data = modern(vec![row.clone(), marker("next")]);
    assert!(parse(&data, ID).is_err());
    assert!(parse(&data, "wrong-id").is_err());
    let mut list = Playlist::first(&data, ID).unwrap();
    let cursor = list.next.take().unwrap();
    let _request = list.pages.request(&Client::new(), cursor).unwrap();
    assert!(list.append(&[row.clone(), marker("next")]).is_err());
    for data in [
        json!({"responseContext":{}}),
        continuation_page("other", vec![row.clone()]),
        continuation_page(ID, Vec::new()),
    ] {
        assert!(continuation::items(data, Some(ID)).is_err());
    }
    for rows in [
        vec![row.clone(), marker(""), row.clone()],
        vec![row.clone(), marker("cursor"), marker("extra")],
        vec![row.clone(), json!({"unknown":{}})],
        vec![row.clone(), marker(&"x".repeat(8193))],
    ] {
        assert!(Playlist::first(&modern(rows), ID).is_err());
    }
}

#[test]
fn enforces_record_limit_across_pages_before_returning_any_tracks() {
    let row = video("abcdefghijk", true);
    let mut first = vec![row.clone(); 499];
    first.push(marker("last"));
    let mut list = Playlist::first(&page(first), ID).unwrap();
    assert_eq!(list.next.take().as_deref(), Some("last"));
    list.append(std::slice::from_ref(&row)).unwrap();
    assert_eq!(list.finish().unwrap().len(), 500);
    let mut oversized = vec![row; 500];
    oversized.push(marker("overflow"));
    assert!(Playlist::first(&page(oversized), ID).is_err());
}

#[test]
fn rejects_a_page_that_ends_before_the_declared_total() {
    let mut data = page(vec![video("abcdefghijk", true)]);
    let rows = &mut data["contents"]["twoColumnBrowseResultsRenderer"]["tabs"][0]["tabRenderer"]["content"]
        ["sectionListRenderer"]["contents"][0]["itemSectionRenderer"]["contents"];
    rows[0]["playlistVideoListRenderer"]["totalVideos"] = "2".into();
    assert!(parse(&data, ID).is_err());
}

#[test]
fn legacy_markers_cannot_redirect_or_change_the_endpoint() {
    let pages = continuation::Pages::new(&Value::Null, "browse");
    let item = |path| {
        json!({"continuationItemRenderer":{"continuationEndpoint":{
            "commandMetadata":{"webCommandMetadata":{"apiUrl":path}},
            "continuationCommand":{"token":"opaque%3D"}
        }}})
    };
    let next = pages.marker(&item("/youtubei/v1/browse")).unwrap();
    assert_eq!(next.as_deref(), Some("opaque%3D"));
    assert!(pages.marker(&item("/youtubei/v1/search")).is_err());
    assert!(pages.marker(&item("https://example.org")).is_err());
}
