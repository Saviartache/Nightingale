use crate::Services;
use crate::catalog::transfer;
use tokio::sync::mpsc;

#[tokio::test]
async fn download_uses_first_permitted_variant_without_persisting_temporary_urls() {
    let temp = tempfile::tempdir().unwrap();
    let services = Services::new(temp.path().join("store"), mpsc::channel(16).0).unwrap();
    let providers = &services.providers;
    let mut video = providers
        .track_link("https://youtu.be/0123456789A")
        .unwrap();
    video.quality = "preview".into();
    video.artwork = Some("https://i.ytimg.com/vi/0123456789A/hqdefault.jpg".into());
    let spec = transfer::download(&services, video).unwrap();
    let saved = serde_json::to_value(spec).unwrap();
    assert!(saved.get("url").is_none());
    assert_eq!(saved["track"]["source_id"], "0123456789A");
    assert!(saved["track"]["artwork"].is_null());
    assert_eq!(saved["track"]["quality"], "");
    let url = "https://example.org/song.mp3";
    let mut track = providers.track_link(url).unwrap();
    let direct = transfer::download(&services, track.clone()).unwrap();
    assert_eq!(serde_json::to_value(direct).unwrap()["url"], url);
    track.local_path = Some("music/file.mp3".into());
    assert!(transfer::download(&services, track).is_err());
}

#[tokio::test]
async fn malformed_import_is_cleaned_up_without_exposing_a_catalog_record() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("store");
    let services = Services::new(root.clone(), mpsc::channel(16).0).unwrap();
    let token = "b2345678-89ab-4cde-8fed-0123456789ab";
    let dir = root.join("temp").join(token);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("bad.wav"), b"broken file").unwrap();
    let result = transfer::import(services.clone(), format!("{token}/bad.wav")).await;
    assert!(result.is_err());
    assert!(!dir.exists());
    assert!(services.db.collection().await.unwrap().is_empty());
}
