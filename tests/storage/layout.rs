use super::Storage;

#[test]
fn fresh_storage_creates_only_directories_for_enabled_modules() {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    for dir in ["music", "artwork", "downloads", "backups", "temp"] {
        assert_eq!(storage.root.join(dir).is_dir(), cfg!(feature = "catalog"));
    }
    assert_eq!(
        storage.root.join("filters").is_dir(),
        cfg!(feature = "adblock")
    );
    for dir in ["providers", "logs", "cache"] {
        assert!(!storage.root.join(dir).exists());
    }
    storage.clear_cache().unwrap();
    assert!(!storage.root.join("cache").exists());
}

#[cfg(unix)]
#[test]
fn cache_cleanup_rejects_a_link_to_another_directory() {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let other = temp.path().join("other");
    std::fs::create_dir(&other).unwrap();
    std::os::unix::fs::symlink(&other, storage.root.join("cache")).unwrap();
    assert!(storage.clear_cache().is_err());
    assert!(other.is_dir());
}
