use std::fs;

use sha2::{Digest, Sha256};

use crate::core::Track;
use crate::core::queue::Queue;
use crate::database::Database;
use crate::storage::{Config, Storage, hex};

mod artwork;
mod playlists;
mod profile;
mod queue;
mod smart;

fn storage() -> (tempfile::TempDir, Storage) {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    storage.ensure_dir("music").unwrap();
    fs::write(storage.resolve(&audio_path()).unwrap(), b"audio").unwrap();
    (temp, storage)
}

fn audio_path() -> String {
    format!("music/{}.flac", hex(&Sha256::digest(b"audio")))
}

fn track() -> Track {
    Track {
        id: "local:1".into(),
        provider: "local".into(),
        source_id: "1".into(),
        title: "Тишина".into(),
        artist: "Björk".into(),
        album: "Песни".into(),
        local_path: Some(audio_path()),
        ..Track::default()
    }
}

#[test]
fn storage_contains_files_and_round_trips_config() {
    let (_temp, storage) = storage();
    for path in [
        "../config.json",
        "/tmp/file",
        "music/../../file",
        "C:\\file",
        "",
    ] {
        assert!(storage.resolve(path).is_err());
    }
    let mut config = storage.config().unwrap();
    assert_eq!(config, Config::default());
    config.volume = 0.1;
    storage.save_config(&config).unwrap();
    assert_eq!(storage.config().unwrap(), config);
    config.volume = f32::NAN;
    assert!(storage.save_config(&config).is_err());
    fs::create_dir_all(storage.root.join("cache")).unwrap();
    fs::write(storage.root.join("cache/test"), b"x").unwrap();
    storage.clear_cache().unwrap();
    assert!(!storage.root.join("cache").exists());
    assert_eq!(storage.config().unwrap().volume, 0.1);
}

#[cfg(unix)]
#[test]
fn linked_music_directory_is_rejected() {
    let (temp, storage) = storage();
    std::os::unix::fs::symlink(temp.path(), storage.root.join("music/link")).unwrap();
    assert!(storage.resolve("music/link/outside").is_err());
}

#[tokio::test]
async fn catalog_search_edit_favorites_and_deletion_are_consistent() {
    let (_temp, storage) = storage();
    let db = Database::open(&storage).unwrap();
    let mut t = track();
    db.upsert(t.clone()).await.unwrap();
    db.upsert(t.clone()).await.unwrap();
    assert_eq!(
        db.search("bjork ТИШ".into(), 0, 5).await.unwrap(),
        [t.clone()]
    );
    assert!(db.search("() *".into(), 0, 5).await.unwrap().is_empty());
    assert!(db.search("".into(), 1, 5).await.unwrap().is_empty());
    t.title = "Природа".into();
    db.edit(t.clone()).await.unwrap();
    assert!(db.search("тиш".into(), 0, 5).await.unwrap().is_empty());
    db.favorite(t.id.clone(), true).await.unwrap();
    t.favorite = true;
    assert_eq!(db.favorites().await.unwrap(), [t.clone()]);
    assert_eq!(db.search("прир".into(), 0, 5).await.unwrap(), [t.clone()]);
    db.remove_local(t.id.clone()).await.unwrap();
    assert!(!storage.root.join(audio_path()).exists());
    assert!(db.get(t.id).await.unwrap().is_none());
    assert!(db.favorites().await.unwrap().is_empty());
}

#[tokio::test]
async fn persistent_queue_and_playlist_restore_preserve_order_and_duplicates() {
    let (_temp, storage) = storage();
    let db = Database::open(&storage).unwrap();
    let tracks = vec![track(), track()];
    db.save_playback(Queue::restore(tracks.clone(), 0), 0)
        .await
        .unwrap();
    db.checkpoint(1, 2345).await.unwrap();
    assert!(db.checkpoint(2, 0).await.is_err());
    let pid = db.create_playlist("Now".into()).await.unwrap();
    db.add_to_playlist(pid, track().id).await.unwrap();
    db.add_to_playlist(pid, track().id).await.unwrap();
    assert!(db.add_to_playlist(pid, "missing".into()).await.is_err());
    db.record_playback(track()).await.unwrap();
    db.put_downloads(vec![("id".into(), "{}".into())])
        .await
        .unwrap();
    db.backup().await.unwrap();
    db.delete_playlist(pid).await.unwrap();
    db.save_playback(Queue::default(), 0).await.unwrap();
    db.remove_download("id".into()).await.unwrap();
    db.remove_local(track().id).await.unwrap();
    assert!(!storage.root.join(audio_path()).exists());
    assert!(db.playlists().await.unwrap().is_empty());
    db.restore().await.unwrap();
    assert_eq!(fs::read(storage.root.join(audio_path())).unwrap(), b"audio");
    let reopened = Database::open(&storage).unwrap();
    assert_eq!(reopened.playlist(pid).await.unwrap(), [track()]);
    assert_eq!(reopened.recent().await.unwrap(), [track()]);
    let (queue, ms) = reopened.playback(false).await.unwrap();
    assert!(!queue.shuffle);
    assert_eq!((queue.tracks, queue.index, ms), (tracks, 1, 2345));
    assert_eq!(reopened.downloads().await.unwrap(), ["{}"]);
}

#[tokio::test]
async fn backup_creates_directories_only_for_referenced_media() {
    let (_temp, storage) = storage();
    let db = Database::open(&storage).unwrap();
    assert!(db.restore().await.is_err());
    assert!(!storage.root.join("backups").exists());
    db.backup().await.unwrap();
    assert!(storage.root.join("backups/database.sqlite3").is_file());
    assert!(!storage.root.join("backups/music").exists());
    assert!(!storage.root.join("backups/artwork").exists());
    db.upsert(track()).await.unwrap();
    db.backup().await.unwrap();
    assert!(storage.root.join("backups").join(audio_path()).is_file());
    assert!(!storage.root.join("backups/artwork").exists());
    db.remove_local(track().id).await.unwrap();
    fs::remove_dir(storage.root.join("music")).unwrap();
    db.restore().await.unwrap();
    assert_eq!(fs::read(storage.root.join(audio_path())).unwrap(), b"audio");
}

#[tokio::test]
async fn invalid_backup_and_untrusted_paths_cannot_replace_user_data() {
    let (_temp, storage) = storage();
    let db = Database::open(&storage).unwrap();
    db.upsert(track()).await.unwrap();
    assert!(db.restore().await.is_err());
    storage.ensure_dir("backups").unwrap();
    fs::write(storage.root.join("backups/database.sqlite3"), b"bad").unwrap();
    assert!(db.restore().await.is_err());
    assert_eq!(db.get(track().id).await.unwrap(), Some(track()));
    let mut invalid = track();
    invalid.local_path = Some("music/../config.json".into());
    assert!(db.upsert(invalid.clone()).await.is_err());
    invalid.local_path = Some("music/user-file.wav".into());
    assert!(db.upsert(invalid).await.is_err());
}

#[tokio::test]
async fn deleting_shared_audio_removes_only_the_last_copy() {
    let (_temp, storage) = storage();
    let db = Database::open(&storage).unwrap();
    let local = track();
    let direct = Track {
        id: "direct:xyz".into(),
        provider: "direct".into(),
        source_id: "https://example.net/shared.flac".into(),
        ..local.clone()
    };
    let file = storage.resolve(&audio_path()).unwrap();
    db.upsert(local.clone()).await.unwrap();
    db.upsert(direct.clone()).await.unwrap();
    db.remove_local(local.id).await.unwrap();
    assert_eq!(fs::read(&file).unwrap(), b"audio");
    db.remove_local(direct.id.clone()).await.unwrap();
    assert!(!file.exists());
    assert!(db.downloaded().await.unwrap().is_empty());
    let remaining = db.get(direct.id).await.unwrap().unwrap();
    assert!(remaining.local_path.is_none());
}

#[tokio::test]
async fn source_collision_rolls_back_both_catalog_and_queue() {
    let (_temp, storage) = storage();
    let db = Database::open(&storage).unwrap();
    let original = track();
    db.save_playback(Queue::restore(vec![original.clone()], 0), 40)
        .await
        .unwrap();
    let conflict = Track {
        id: "duplicate".into(),
        title: "Collision".into(),
        ..original.clone()
    };
    assert!(db.record_playback(conflict.clone()).await.is_err());
    assert!(db.recent().await.unwrap().is_empty());
    let invalid = Queue::restore(vec![conflict], 0);
    assert!(db.save_playback(invalid, 1).await.is_err());
    let (queue, ms) = db.playback(false).await.unwrap();
    assert_eq!((queue.tracks, queue.index, ms), (vec![original], 0, 40));
    let missing = db.search("collision".into(), 0, 1).await.unwrap();
    assert!(missing.is_empty());
}

#[tokio::test]
async fn corrupted_media_prevents_restore_and_preserves_live_catalog() {
    let (_temp, storage) = storage();
    let db = Database::open(&storage).unwrap();
    db.upsert(track()).await.unwrap();
    db.backup().await.unwrap();
    db.remove_local(track().id).await.unwrap();
    let backup = storage.root.join("backups").join(audio_path());
    fs::write(&backup, b"tampered").unwrap();
    db.create_playlist("Keep".into()).await.unwrap();
    assert!(db.restore().await.is_err());
    assert_eq!(db.playlists().await.unwrap()[0].1, "Keep");
    assert!(!storage.root.join(audio_path()).exists());
}

#[tokio::test]
async fn old_queue_and_favorites_do_not_undo_edits_or_recreate_removed_copies() {
    let (_temp, storage) = storage();
    let db = Database::open(&storage).unwrap();
    let old = track();
    db.upsert(old.clone()).await.unwrap();
    let mut edited = old.clone();
    edited.artist = "Новый исполнитель".into();
    edited.album = "Новый альбом".into();
    db.edit(edited.clone()).await.unwrap();
    db.save_playback(Queue::restore(vec![old.clone()], 0), 0)
        .await
        .unwrap();
    db.favorite(old.id.clone(), true).await.unwrap();
    edited.favorite = true;
    assert_eq!(db.favorites().await.unwrap(), [edited]);
    db.remove_local(old.id.clone()).await.unwrap();
    let stale = Queue::restore(vec![old.clone()], 0);
    assert!(db.save_playback(stale, 0).await.is_err());
    assert!(db.get(old.id).await.unwrap().is_none());
}

#[tokio::test]
async fn merge_saved_restores_offline_identity_without_reordering_public_results() {
    let (_temp, storage) = storage();
    let db = Database::open(&storage).unwrap();
    let mut saved = Track {
        id: "youtube:abcdefghijk".into(),
        provider: "youtube".into(),
        source_id: "abcdefghijk".into(),
        format: "flac".into(),
        quality: "Lossless".into(),
        ..track()
    };
    db.upsert(saved.clone()).await.unwrap();
    saved.artist = "Редакция".into();
    db.edit(saved.clone()).await.unwrap();
    db.favorite(saved.id.clone(), true).await.unwrap();
    let public = Track {
        id: saved.id.clone(),
        provider: saved.provider.clone(),
        source_id: saved.source_id.clone(),
        title: "Remote".into(),
        artwork: Some("https://i.ytimg.com/image.jpg".into()),
        duration_ms: 123_000,
        ..Track::default()
    };
    let mut batch = vec![public.clone(); 5];
    batch[0].id = "missing".into();
    batch[2].provider = "different".into();
    batch[3].source_id = "different".into();
    let merged = db.merge_saved(batch.clone()).await.unwrap();
    saved.favorite = true;
    saved.artwork = public.artwork.clone();
    saved.duration_ms = public.duration_ms;
    batch[1] = saved.clone();
    batch[4] = saved.clone();
    assert_eq!(merged, batch);
    let art = format!("artwork/{}.jpg", hex(&Sha256::digest(b"cover")));
    storage.ensure_dir("artwork").unwrap();
    fs::write(storage.resolve(&art).unwrap(), b"cover").unwrap();
    saved.artwork = Some(art);
    db.upsert(saved.clone()).await.unwrap();
    assert_eq!(db.merge_saved(vec![public]).await.unwrap(), [saved]);
}
