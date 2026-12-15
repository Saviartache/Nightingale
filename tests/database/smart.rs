use super::{Database, storage, track};

#[tokio::test]
async fn smart_playlists_keep_live_sources_and_rules_across_restore() {
    let (_temp, storage) = storage();
    let db = Database::open(&storage).unwrap();
    let source = db.create_playlist("Source".into()).await.unwrap();
    let rule = r#"{"query":"тишина"}"#.to_string();
    let mix = db
        .create_smart("Quiet".into(), Some(source), rule.clone())
        .await
        .unwrap();
    let all = db
        .create_smart("All".into(), None, "{}".into())
        .await
        .unwrap();
    let (entries, smart) = db.playlist_index().await.unwrap();
    assert_eq!(entries.len(), 3);
    assert_eq!(smart[&mix], Some(source));
    assert_eq!(smart[&all], None);
    assert!(db.add_track(mix, track()).await.is_err());
    assert!(db.get(track().id).await.unwrap().is_none());
    assert!(db.delete_playlist(source).await.is_err());
    db.backup().await.unwrap();
    db.delete_playlist(mix).await.unwrap();
    db.delete_playlist(source).await.unwrap();
    db.restore().await.unwrap();
    assert_eq!(db.smart_rule(mix).await.unwrap(), (Some(source), rule));
    assert_eq!(db.smart_rule(all).await.unwrap(), (None, "{}".into()));
}

#[tokio::test]
async fn invalid_smart_definitions_never_leave_empty_playlists() {
    let (_temp, storage) = storage();
    let db = Database::open(&storage).unwrap();
    let first = db
        .create_smart("All".into(), None, "{}".into())
        .await
        .unwrap();
    for (name, source, rule) in [
        ("All", None, "{}"),
        ("Missing", Some(999), "{}"),
        ("Nested", Some(first), "{}"),
        ("Malformed", None, "{"),
        ("Empty", None, "[]"),
    ] {
        assert!(
            db.create_smart(name.into(), source, rule.into())
                .await
                .is_err()
        );
    }
    assert_eq!(db.playlists().await.unwrap(), [(first, "All".into())]);
}
