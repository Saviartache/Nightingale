use super::{Database, Track, storage, track};

#[tokio::test]
async fn personal_collection_excludes_transient_plays_and_merges_all_saved_sources() {
    let (_temp, storage) = storage();
    let db = Database::open(&storage).unwrap();
    let song = |id: &str| Track {
        id: format!("service:{id}"),
        provider: "service".into(),
        source_id: id.into(),
        title: id.into(),
        ..Track::default()
    };
    let played = song("played");
    db.record_playback(played.clone()).await.unwrap();
    assert!(db.collection().await.unwrap().is_empty());
    assert!(db.playlists().await.unwrap().is_empty());
    let id = db.create_playlist("Mixed".into()).await.unwrap();
    let added = song("added");
    let starred = song("starred");
    let mut downloaded = song("downloaded");
    downloaded.local_path = track().local_path;
    db.upsert(downloaded.clone()).await.unwrap();
    db.upsert(starred.clone()).await.unwrap();
    db.favorite(starred.id.clone(), true).await.unwrap();
    assert!(db.add_track(id, added.clone()).await.unwrap());
    assert!(!db.add_track(id, added.clone()).await.unwrap());
    assert!(db.add_track(id, track()).await.unwrap());
    assert!(db.add_track(-1, song("invalid")).await.is_err());
    assert!(db.get(song("invalid").id).await.unwrap().is_none());
    assert_eq!(db.playlist(id).await.unwrap(), [added.clone(), track()]);
    db.record_playback(added.clone()).await.unwrap();
    db.record_playback(track()).await.unwrap();
    db.record_playback(played.clone()).await.unwrap();
    db.record_playback(played.clone()).await.unwrap();
    let collection = db.collection().await.unwrap();
    assert_eq!(collection.len(), 4);
    assert!(collection.contains(&added));
    assert!(collection.contains(&downloaded));
    assert_eq!(collection[0].id, starred.id);
    assert_eq!(db.history(0, 2).await.unwrap(), [played, track()]);
    assert_eq!(db.history(2, 2).await.unwrap(), [added]);
    db.delete_playlist(id).await.unwrap();
    assert_eq!(db.collection().await.unwrap().len(), 3);
}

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
