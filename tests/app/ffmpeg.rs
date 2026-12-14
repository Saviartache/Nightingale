use super::*;
use std::io::{Cursor, Write};
use zip::write::SimpleFileOptions;

#[test]
fn releases_require_stable_versions_exact_builds_and_a_digest() {
    let official = r#"<a href="https://ffmpeg.org/releases/ffmpeg-9.1.1.tar.xz">Latest</a>"#;
    assert_eq!(release::stable(official).unwrap(), "9.1.1");
    for bad in ["9.1-git", "9..1", "9.2/../foo", "9", "9.2.3.4"] {
        let link = format!("https://ffmpeg.org/releases/ffmpeg-{bad}.tar.xz");
        assert!(release::stable(&link).is_err());
    }

    let asset = "ffmpeg-n9.1-latest-win64-lgpl-9.1.zip";
    let digest = "a".repeat(64);
    let metadata = serde_json::json!({"assets":[
        {"name":"ffmpeg-master-latest-win64-lgpl.zip", "digest":"sha256:invalid"},
        {"name":asset, "digest":format!("sha256:{digest}")}
    ]});
    let package = release::github(&metadata.to_string(), "9.1.1", "win64").unwrap();
    assert_eq!(package.digest, digest);
    assert!(package.url.ends_with(asset));
    assert!(release::github(&metadata.to_string(), "9.1", "linux64").is_err());
    assert!(release::github(&metadata.to_string(), "9.2", "win64").is_err());
    let invalid = metadata.to_string().replace(&digest, "xyz");
    assert!(release::github(&invalid, "9.1", "win64").is_err());
}

#[test]
fn external_redirects_and_mismatched_macos_releases_are_rejected() {
    let path = "/download/macos/arm64/1795207104_9.1/ffmpeg.zip";
    assert!(release::mac_path(path, "arm64", "9.1").is_ok());
    for bad in [
        "https://example.com/download/macos/arm64/1795207104_9.1/ffmpeg.zip",
        "/download/macos/amd64/1795207104_9.1/ffmpeg.zip",
        "/download/macos/arm64/1795207104_9.0/ffmpeg.zip",
        "/download/macos/arm64/../9.1/ffmpeg.zip",
    ] {
        assert!(release::mac_path(bad, "arm64", "9.1").is_err());
    }
    let valid = "https://release-assets.githubusercontent.com/github-production-release-asset/292087234/id?sig=test";
    assert!(http::asset_url(valid).is_ok());
    for bad in [
        valid.replace("https:", "http:"),
        valid.replace(".com/", ".com.example.org/"),
        valid.replace(".com/", ".com:8080/"),
        valid.replace("292087234", "1234"),
    ] {
        assert!(http::asset_url(&bad).is_err());
    }
}

fn zip_fixture(name: &str) -> std::fs::File {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file(name, SimpleFileOptions::default()).unwrap();
    zip.write_all(b"test data").unwrap();
    let mut archive = tempfile::tempfile().unwrap();
    archive
        .write_all(&zip.finish().unwrap().into_inner())
        .unwrap();
    archive
}

#[test]
fn installer_reads_only_the_requested_zip_member() {
    let mut output = Vec::new();
    assert!(archive::unzip(zip_fixture("../ffmpeg"), "ffmpeg", &mut output).is_err());
    assert!(output.is_empty());
    archive::unzip(zip_fixture("ffmpeg"), "ffmpeg", &mut output).unwrap();
    assert_eq!(output, b"test data");
}

#[test]
fn a_file_in_documents_is_never_trusted_without_a_matching_private_receipt() {
    let root = tempfile::tempdir().unwrap();
    let storage = Storage::at(root.path().join("docs")).unwrap();
    let files = Files::new(storage, root.path().join("cache")).unwrap();
    std::fs::create_dir_all(files.bin().unwrap()).unwrap();
    let path = files.path().unwrap();
    std::fs::write(&path, "original").unwrap();
    assert!(files.cached().is_none());
    let digest = crate::storage::file_hash(&path).unwrap();
    files.record("9.1", &digest).unwrap();
    assert_eq!(files.cached().unwrap().version, "9.1");
    std::fs::write(path, "modified").unwrap();
    assert!(files.cached().is_none());
}

#[cfg(unix)]
#[test]
fn installer_rejects_redirected_binary_directories() {
    let root = tempfile::tempdir().unwrap();
    let storage = Storage::at(root.path().join("docs")).unwrap();
    let files = Files::new(storage, root.path().join("cache")).unwrap();
    std::os::unix::fs::symlink(root.path(), files.bin().unwrap()).unwrap();
    assert!(files.bin().is_err());
    assert!(files.path().is_err());
}

#[tokio::test]
async fn checks_the_binary_digest_again_immediately_before_playback() {
    let root = tempfile::tempdir().unwrap();
    let storage = Storage::at(root.path().join("docs")).unwrap();
    let files = Files::new(storage, root.path().join("cache")).unwrap();
    let bin = files.bin().unwrap();
    files::create_private_dir(&bin).unwrap();
    let mut temporary = tempfile::NamedTempFile::new_in(&bin).unwrap();
    temporary.write_all(b"test data").unwrap();
    files.publish(temporary, "9.1").unwrap();
    let path = files.path().unwrap();
    let program = || Program {
        path: path.clone(),
        managed: Some(files.clone()),
    };
    assert_eq!(program().verified().await.unwrap(), path);
    files.record("9.1", &"f".repeat(64)).unwrap();
    assert!(program().verified().await.is_err());
}

#[cfg(target_os = "macos")]
#[tokio::test]
async fn macos_never_installs_an_unsigned_executable() {
    let root = tempfile::tempdir().unwrap();
    let result = archive::extract(zip_fixture("ffmpeg"), "ffmpeg".into(), root.path().into()).await;
    assert!(result.unwrap_err().contains("подпись"));
    assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 0);
}
