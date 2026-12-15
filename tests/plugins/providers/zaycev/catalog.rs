use super::*;

#[test]
fn only_embedded_json_for_the_requested_track_is_accepted() {
    let html = r#"<script>window.fake = {};</script>
        <script id="__NEXT_DATA__" type="application/json">{"props":{"initialReduxState":{
            "track":{"info":{"id":"101","track":"One","artistName":"A","durationTime":270,
                "bigImageJpg":"https://unknown.example.org/image.jpg","notAvailable":false}}
        }}}</script><footer/>"#;
    let mut state = extract(html).unwrap();
    let site = super::super::tests::provider().site();
    let track = metadata(&site, &state, 101).unwrap();
    assert_eq!(track.duration_ms, 270_000);
    assert_eq!(track.title, "One");
    assert!(track.artwork.is_none());
    assert!(metadata(&site, &state, 102).is_err());
    state["track"]["info"]["notAvailable"] = Value::Bool(true);
    assert!(metadata(&site, &state, 101).is_err());
    assert!(extract("<html>login required</html>").is_err());
    assert!(extract(&format!("{DATA}run()</script>")).is_err());
}
