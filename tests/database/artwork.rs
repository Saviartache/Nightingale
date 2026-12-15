use super::{Database, storage, track};
use rusqlite::Connection;

#[tokio::test]
async fn artwork_previews_are_bounded_persistent_and_independent_of_tracks() {
    let (_temp, storage) = storage();
    let db = Database::open(&storage).unwrap();
    let keys = vec!["local:1".to_string(), "youtube:abcdefghijk".into()];
    let pixels = vec![37; 256];
    db.upsert(track()).await.unwrap();
    db.store_artwork_preview(keys[1].clone(), pixels.clone())
        .await
        .unwrap();
    assert!(
        db.store_artwork_preview(keys[0].clone(), vec![1; 255])
            .await
            .is_err()
    );
    let reopened = Database::open(&storage).unwrap();
    assert_eq!(
        reopened.artwork_previews(keys.clone()).await.unwrap(),
        [(keys[0].clone(), None), (keys[1].clone(), Some(pixels))]
    );
    reopened.clear_artwork_previews().await.unwrap();
    let rows = db.artwork_previews(keys).await.unwrap();
    assert!(rows.iter().all(|(_, preview)| preview.is_none()));
    assert_eq!(db.get(track().id).await.unwrap(), Some(track()));
}

#[test]
fn artwork_preview_eviction_preserves_the_most_recent_entries() {
    let (_temp, storage) = storage();
    let db = super::super::connect(&storage).unwrap();
    db.execute_batch(
        "INSERT INTO artwork_previews(digest, rgba) VALUES(zeroblob(32), zeroblob(256));
         INSERT INTO artwork_previews(rowid, digest, rgba)
         VALUES(8193, CAST(printf('%032d', 1) AS BLOB), zeroblob(256));",
    )
    .unwrap();
    let count: u32 = db
        .query_row("SELECT count(*) FROM artwork_previews", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(count, 1);
}

#[tokio::test]
async fn version_two_catalog_gains_empty_preview_storage_without_losing_metadata() {
    let (_temp, storage) = storage();
    let db = Database::open(&storage).unwrap();
    db.upsert(track()).await.unwrap();
    drop(db);
    {
        let old = Connection::open(storage.resolve("database.sqlite3").unwrap()).unwrap();
        old.execute_batch(
            "ALTER TABLE playback_queue DROP COLUMN resume;
             DROP TABLE playback_context;
             DROP TABLE playback_context_tracks;
             DROP TABLE smart_playlists;
             DROP TABLE artwork_previews;
             PRAGMA user_version=2;",
        )
        .unwrap();
    }
    let db = Database::open(&storage).unwrap();
    assert_eq!(db.get(track().id).await.unwrap(), Some(track()));
    assert_eq!(
        db.artwork_previews(vec![track().id]).await.unwrap(),
        [(track().id, None)]
    );
}
