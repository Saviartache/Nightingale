use super::*;
use serde_json::json;

const ELEMENTS: [&str; 10] = [
    "cover", "title", "artist", "album", "quality", "status", "provider", "time", "duration",
    "progress",
];

#[test]
fn all_elements_support_independent_offsets_and_scaling() {
    let mut style = defaults();
    for id in ELEMENTS {
        for axis in ["X", "Y"] {
            let offset = format!("{id}{axis}");
            let scale = format!("{id}Scale{axis}");
            assert_eq!(style[&offset], 0);
            assert_eq!(style[&scale], 100);
            style[&offset] = json!(if axis == "X" { -7680 } else { 7680 });
            style[&scale] = json!(if axis == "X" { 5 } else { 1000 });
        }
    }
    assert_eq!(parse(&serde_json::to_vec(&style).unwrap()), Some(style));
}

#[test]
fn custom_transforms_require_bounded_ids_and_integer_positions_and_scales() {
    let mut style = defaults();
    for invalid in [
        json!([]),
        json!({"": [0, 0, 100, 100]}),
        json!({"A": [0, 0, 100, 100]}),
        json!({"g": [0, 0, 100, 100]}),
        json!({"0123456789abcdef0": [0, 0, 100, 100]}),
        json!({"a": [0, 0, 100]}),
        json!({"a": [0, 0, 100, 100, 0]}),
        json!({"a": [0, 1.5, 100, 100]}),
        json!({"a": [0, 0, "100", 100]}),
        json!({"a": [-7681, 0, 100, 100]}),
        json!({"a": [0, 7681, 100, 100]}),
        json!({"a": [0, 0, 4, 100]}),
        json!({"a": [0, 0, 100, 1001]}),
    ] {
        style.insert("htmlTransforms".into(), invalid);
        assert!(parse(&serde_json::to_vec(&style).unwrap()).is_none());
    }
}

#[tokio::test]
async fn custom_transforms_round_trip_at_the_record_limit() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::at(dir.path().to_owned()).unwrap();
    let (styles, failed) = Styles::load(storage.clone()).await;
    assert!(!failed);
    let mut style = defaults();
    assert_eq!(style["htmlTransforms"], json!({}));
    for i in 0..256 {
        style["htmlTransforms"][format!("{i:016x}")] = json!([-7680, 7680, 5, 1000]);
    }
    let parsed = parse(&serde_json::to_vec(&style).unwrap()).unwrap();
    styles.save(parsed).await.unwrap();
    assert_eq!(read(&storage).unwrap(), style);
    style["htmlTransforms"]["a"] = json!([1, 2, 100, 100]);
    assert!(parse(&serde_json::to_vec(&style).unwrap()).is_none());
}

#[test]
fn only_saved_legacy_settings_inherit_the_shared_time_offsets() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::at(dir.path().to_owned()).unwrap();
    let path = storage.resolve(FILE).unwrap();
    let mut expected = defaults();
    expected["timeX"] = json!(-42);
    expected["timeY"] = json!(74);
    expected["durationX"] = expected["timeX"].clone();
    expected["durationY"] = expected["timeY"].clone();
    expected["titleColor"] = json!("#012345");
    expected["html"] = json!("<b>{{artist}}</b>");
    let mut old = expected.clone();
    for id in ELEMENTS {
        old.remove(&format!("{id}ScaleX"));
        old.remove(&format!("{id}ScaleY"));
    }
    for key in ["durationX", "durationY", "htmlTransforms"] {
        old.remove(key);
    }
    write_json(&path, &old).unwrap();
    assert_eq!(read(&storage).unwrap(), expected);
    assert!(parse(&serde_json::to_vec(&old).unwrap()).is_none());

    old.insert("unknown".into(), json!(true));
    write_json(&path, &old).unwrap();
    assert!(read(&storage).is_none());
    old.remove("unknown");
    old.remove("showCover");
    write_json(&path, &old).unwrap();
    assert!(read(&storage).is_none());
}
