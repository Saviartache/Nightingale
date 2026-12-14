use serde_json::{Value, json};

use super::parse;

const ID: &str = "PL_1AbC-abc";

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
