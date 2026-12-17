use std::fs;

use sha2::{Digest, Sha256};

use crate::core::Track;
use crate::database::Database;
use crate::library::{import, register};
use crate::storage::{Storage, hex};

pub(crate) fn wav() -> Vec<u8> {
    let mut bytes = b"RIFF\xA4\x00\x00\x00WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x80\x3e\0\0\x02\0\x10\0data\x80\0\0\0".to_vec();
    bytes.resize(172, 0);
    bytes
}

#[tokio::test]
async fn import_uses_content_hash_and_preserves_catalog_edits() {
    let temp = tempfile::tempdir().unwrap();
    let store = Storage::at(temp.path().join("store")).unwrap();
    let db = Database::open(&store).unwrap();
    let source = temp.path().join("Track.dat");
    fs::write(&source, wav()).unwrap();
    let mut t = import(&store, &db, source.clone()).await.unwrap();
    assert_eq!(t.title, "Track");
    assert_eq!(t.format, "wav");
    assert_eq!(t.bitrate_kbps(), Some(128));
    assert_eq!(t.sample_rate_hz(), Some(8_000));
    assert_eq!(t.duration_ms, 8);
    assert_eq!(t.source_id.len(), 64);
    let path = store.resolve(t.local_path.as_ref().unwrap()).unwrap();
    assert_eq!(fs::read(path).unwrap(), wav());
    t.title = "New title".into();
    db.edit(t.clone()).await.unwrap();
    assert_eq!(import(&store, &db, source.clone()).await.unwrap(), t);
    assert_eq!(fs::read_dir(store.root.join("music")).unwrap().count(), 1);
    assert!(!store.root.join("artwork").exists());
    assert!(!store.root.join("temp").exists());
    db.remove_local(t.id).await.unwrap();
    assert_eq!(fs::read(source).unwrap(), wav());
}

#[tokio::test]
async fn attached_file_plays_offline_without_changing_provider_identity() {
    use crate::core::PlaybackSource;
    use crate::plugins::providers::{DirectProvider, ProviderRegistry};
    let temp = tempfile::tempdir().unwrap();
    let store = Storage::at(temp.path().join("store")).unwrap();
    let db = Database::open(&store).unwrap();
    let path = temp.path().join("song.wav");
    fs::write(&path, wav()).unwrap();
    let mut remote = DirectProvider::track("https://example.net/song.wav").unwrap();
    remote.title = "My track".into();
    let saved = crate::library::attach(&store, &db, remote.clone(), path.clone())
        .await
        .unwrap();
    assert_eq!(saved.id, remote.id);
    assert_eq!(saved.title, remote.title);
    assert_eq!(saved.format, "wav");
    assert_eq!(saved.bitrate_kbps(), Some(128));
    assert_eq!(saved.sample_rate_hz(), Some(8_000));
    let registry = ProviderRegistry::default();
    let source = registry.resolve(saved.clone(), false).await.unwrap();
    assert_eq!(source, PlaybackSource::Local(saved.local_path.unwrap()));
    assert!(
        crate::library::attach(&store, &db, remote, path.clone())
            .await
            .is_err()
    );
    db.remove_local(saved.id.clone()).await.unwrap();
    assert!(
        db.get(saved.id)
            .await
            .unwrap()
            .unwrap()
            .local_path
            .is_none()
    );
    assert_eq!(fs::read(path).unwrap(), wav());
}

#[test]
fn legacy_quality_does_not_confuse_bitrate_and_sample_rate() {
    let mut track = Track::default();
    for (quality, bitrate, sample_rate) in [
        ("128 кбит/с", Some(128), None),
        ("320 kb/s", Some(320), None),
        ("192 kbps", Some(192), None),
        ("44100 Гц", None, Some(44_100)),
        ("128 кбит/с · 44100 Гц", Some(128), Some(44_100)),
        ("0 кбит/с · 0 Гц", None, None),
        ("999999999999999 кбит/с", None, None),
        ("Lossless", None, None),
    ] {
        track.quality = quality.into();
        assert_eq!(track.bitrate_kbps(), bitrate, "{quality}");
        assert_eq!(track.sample_rate_hz(), sample_rate, "{quality}");
    }
}

#[tokio::test]
async fn registration_rejects_external_paths_and_malformed_audio() {
    let temp = tempfile::tempdir().unwrap();
    let store = Storage::at(temp.path().join("store")).unwrap();
    let db = Database::open(&store).unwrap();
    let source = temp.path().join("track.wav");
    fs::write(&source, b"broken file").unwrap();
    let files = || {
        fs::read_dir(&store.root)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect::<std::collections::BTreeSet<_>>()
    };
    let initial = files();
    assert!(import(&store, &db, source.clone()).await.is_err());
    assert_eq!(files(), initial);
    let track = Track {
        id: "direct:abc".into(),
        provider: "direct".into(),
        source_id: "https://example.net/test.wav".into(),
        title: "Test".into(),
        ..Track::default()
    };
    fs::write(&source, wav()).unwrap();
    assert!(register(&store, &db, track.clone(), source).await.is_err());
    let name = format!("music/{}.wav", hex(&Sha256::digest(wav())));
    let local = store.resolve(&name).unwrap();
    store.ensure_dir("music").unwrap();
    fs::write(&local, wav()).unwrap();
    let registered = register(&store, &db, track.clone(), local.clone())
        .await
        .unwrap();
    assert_eq!(db.downloaded().await.unwrap(), [registered]);
    db.remove_local(track.id.clone()).await.unwrap();
    assert!(!local.exists());
    let saved = db.get(track.id).await.unwrap().unwrap();
    assert_eq!(saved.source_id, track.source_id);
    assert_eq!(saved.local_path, None);
}
