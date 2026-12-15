use super::{CatalogKind, MAX_PAGES, Section, finish, item, search_results};
use serde_json::{Value, json};

fn results() -> Value {
    json!({
        "search": {"popularInSearch": false},
        "artist": {
            "onPage": {"search": {"limit": 10, "relatedMetadata": {
                "page": 2, "pagesCount": 2, "list": [42, 17]
            }}},
            "info": {
                "17": {"name": "Beta"},
                "42": {"name": " Alpha ", "genres": [{"name": "Рок"}]}
            }
        }
    })
}

#[test]
fn artists_follow_site_order_and_use_optional_genres() {
    let state = results();
    let (ids, more) = search_results(&state, 2).unwrap();
    assert!(!more);
    let first = item(&state, ids[0].to_string()).unwrap();
    assert_eq!(first.kind, CatalogKind::Artist);
    assert_eq!(first.id, "42");
    assert_eq!(first.title, "Alpha");
    assert_eq!(first.subtitle, "Рок");
    let second = item(&state, ids[1].to_string()).unwrap();
    assert_eq!(second.title, "Beta");
    assert!(second.subtitle.is_empty());
}

#[test]
fn popular_substitutes_are_never_returned_as_matches() {
    let mut state = results();
    state["search"]["popularInSearch"] = json!(true);
    assert_eq!(search_results(&state, 2).unwrap(), (&[][..], false));
}

#[test]
fn reject_missing_or_inconsistent_artist_data() {
    let mut state = results();
    assert!(search_results(&state, 3).is_err());
    assert!(item(&state, "99".into()).is_err());
    state["artist"]["info"]["17"]["name"] = json!("\n ");
    assert!(item(&state, "17".into()).is_err());
    state["search"] = Value::Null;
    assert!(search_results(&state, 2).is_err());
}

const KEY: &str = "artist_42-popularity";

fn section(ids: &[u64], page: u64, pages: u64) -> Value {
    let mut state = json!({"playlist": {
        "status": {(KEY): {"page": page, "pagesCount": pages, "limit": 10}},
        "trackIds": {(KEY): ids},
        "info": {}
    }});
    for id in ids {
        state["playlist"]["info"][id.to_string()] = json!({
            "track": "Song", "artistName": "Alpha", "bitrate": 320, "duration": "03:35",
            "artistId": 42, "playbackEnabled": true, "downloadEnabled": false
        });
    }
    state
}

#[test]
fn full_discography_keeps_main_order_and_appends_unique_collaborations() {
    let first = section(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10], 1, 2);
    let site = super::super::tests::provider().site();
    let mut main = Section::first(&site, &first, KEY.into()).unwrap();
    main.append(&site, &section(&[11], 2, 2), 2).unwrap();
    let mut feats = Section::first(&site, &section(&[2, 11, 12], 1, 1), KEY.into()).unwrap();
    feats.append(&site, &Value::Null, 2).unwrap();
    let page = finish(item(&results(), "42".into()).unwrap(), main, feats);
    assert_eq!(page.title, "Alpha");
    assert_eq!(page.tracks.len(), 12);
    for (index, track) in page.tracks.iter().enumerate() {
        assert_eq!(track.source_id, (index + 1).to_string());
    }
}

#[test]
fn empty_sections_are_valid_but_partial_or_oversized_sections_fail() {
    let site = super::super::tests::provider().site();
    let empty = Section::first(&site, &section(&[], 1, 1), KEY.into()).unwrap();
    assert!(empty.tracks.is_empty());
    assert!(Section::first(&site, &section(&[1], 1, 2), KEY.into()).is_err());
    let oversized = section(&[1], 1, MAX_PAGES + 1);
    assert!(Section::first(&site, &oversized, KEY.into()).is_err());
    let first = section(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10], 1, 2);
    let mut main = Section::first(&site, &first, KEY.into()).unwrap();
    assert!(main.append(&site, &first, 2).is_err());
    assert!(main.append(&site, &section(&[11], 2, 3), 2).is_err());
    assert!(main.append(&site, &section(&[], 2, 2), 2).is_err());
}
