use super::{Database, Track, storage, track};

#[tokio::test]
async fn playlist_import_deduplicates_and_preserves_earliest_position_and_edits() {
    let (_temp, storage) = storage();
    let db = Database::open(&storage).unwrap();
    let first = track();
    let second = Track {
        id: "youtube:abcdefghijk".into(),
        provider: "youtube".into(),
        source_id: "abcdefghijk".into(),
        title: "YouTube · abcdefghijk".into(),
        ..Track::default()
    };
    db.upsert(first.clone()).await.unwrap();
    let mut edited = first.clone();
    edited.title = "My title".into();
    db.edit(edited.clone()).await.unwrap();
    let batch = vec![first.clone(), first, second.clone()];
    let id = db.import_playlist("Imported".into(), batch).await.unwrap();
    assert_eq!(db.playlist(id).await.unwrap(), [edited, second]);
}

#[tokio::test]
async fn playlist_import_rolls_back_on_invalid_tracks_and_empty_input() {
    let (_temp, storage) = storage();
    let db = Database::open(&storage).unwrap();
    for batch in [vec![], vec![track(), Track::default()]] {
        assert!(db.import_playlist("Imported".into(), batch).await.is_err());
        assert!(db.playlists().await.unwrap().is_empty());
        assert!(db.get(track().id).await.unwrap().is_none());
    }
}
