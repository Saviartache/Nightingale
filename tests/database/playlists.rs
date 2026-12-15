use super::{Database, Track, storage, track};

fn song(id: &str) -> Track {
    Track {
        id: format!("service:{id}"),
        provider: "service".into(),
        source_id: id.into(),
        title: id.into(),
        ..Track::default()
    }
}

#[tokio::test]
async fn personal_collection_excludes_transient_plays_and_merges_all_saved_sources() {
    let (_temp, storage) = storage();
    let db = Database::open(&storage).unwrap();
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

#[tokio::test]
async fn album_append_preserves_order_edits_and_existing_positions_after_removal() {
    let (_temp, storage) = storage();
    let db = Database::open(&storage).unwrap();
    let id = db
        .import_playlist("Mix".into(), vec![song("removed"), song("B")])
        .await
        .unwrap();
    db.remove_from_playlist(id, song("removed").id)
        .await
        .unwrap();
    let mut edited = song("A");
    db.upsert(edited.clone()).await.unwrap();
    edited.album = "Мой альбом".into();
    db.edit(edited.clone()).await.unwrap();

    let album = vec![song("A"), song("B"), song("A"), song("C")];
    assert_eq!(db.add_tracks(id, album.clone()).await.unwrap(), 2);
    assert_eq!(db.add_tracks(id, album).await.unwrap(), 0);
    assert_eq!(
        db.playlist(id).await.unwrap(),
        [song("B"), edited, song("C")]
    );
}

#[tokio::test]
async fn album_append_rejects_empty_invalid_and_smart_targets_atomically() {
    let (_temp, storage) = storage();
    let db = Database::open(&storage).unwrap();
    let id = db
        .import_playlist("Mix".into(), vec![song("A")])
        .await
        .unwrap();
    let smart = db
        .create_smart("Auto".into(), Some(id), "{}".into())
        .await
        .unwrap();
    for (playlist, batch) in [
        (id, Vec::new()),
        (id, vec![song("B"), Track::default()]),
        (-1, vec![song("B")]),
        (smart, vec![song("B")]),
    ] {
        assert!(db.add_tracks(playlist, batch).await.is_err());
        assert!(db.get(song("B").id).await.unwrap().is_none());
        assert_eq!(db.playlist(id).await.unwrap(), [song("A")]);
    }
}

#[tokio::test]
async fn playlist_save_fills_missing_albums_without_changing_other_metadata() {
    let (_temp, storage) = storage();
    let db = Database::open(&storage).unwrap();
    let mut played = song("played");
    played.artist = "Original".into();
    db.record_playback(played.clone()).await.unwrap();
    let mut downloaded = song("offline");
    downloaded.artist = "Other".into();
    downloaded.local_path = track().local_path;
    db.upsert(downloaded.clone()).await.unwrap();
    let release = |saved: &Track| Track {
        title: "Remote".into(),
        artist: "Changed".into(),
        album: "Release".into(),
        local_path: None,
        ..saved.clone()
    };
    let mut found = db
        .merge_saved(vec![release(&played), release(&downloaded)])
        .await
        .unwrap();
    let offline = found.pop().unwrap();
    assert_eq!(offline.album, "Release");
    db.record_playback(offline.clone()).await.unwrap();
    assert_eq!(
        db.get(offline.id.clone()).await.unwrap(),
        Some(downloaded.clone())
    );
    let id = db.import_playlist("Saved".into(), found).await.unwrap();
    assert!(db.add_track(id, offline).await.unwrap());
    played.album = "Release".into();
    downloaded.album = "Release".into();
    assert_eq!(db.playlist(id).await.unwrap(), [played.clone(), downloaded]);
    assert_eq!(
        db.album("Release".into(), "Original".into()).await.unwrap(),
        [played]
    );
}

#[tokio::test]
async fn playlist_save_respects_edits_existing_albums_and_source_identity() {
    let (_temp, storage) = storage();
    let db = Database::open(&storage).unwrap();
    let edited = song("edited");
    db.upsert(edited.clone()).await.unwrap();
    db.edit(edited.clone()).await.unwrap();
    let mut known = song("known");
    known.album = "Original".into();
    db.upsert(known.clone()).await.unwrap();
    let mut tracks = vec![edited.clone(), known.clone()];
    for saved in &mut tracks {
        saved.album = "Alternative".into();
    }
    let id = db.import_playlist("Mix".into(), tracks).await.unwrap();
    assert_eq!(db.playlist(id).await.unwrap(), [edited, known]);

    let saved = song("saved");
    db.upsert(saved.clone()).await.unwrap();
    let mut wrong = saved.clone();
    wrong.album = "Wrong".into();
    wrong.source_id = "other".into();
    assert!(db.add_track(id, wrong.clone()).await.is_err());
    wrong.source_id.clone_from(&saved.source_id);
    wrong.provider = "different".into();
    assert!(db.add_track(id, wrong).await.is_err());
    assert_eq!(db.get(saved.id.clone()).await.unwrap(), Some(saved));
}
