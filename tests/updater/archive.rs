use super::*;
use std::fs;

#[cfg(target_os = "macos")]
const MEMBER: &str = "Nightingale.app/Contents/MacOS/Nightingale";
#[cfg(not(target_os = "macos"))]
const MEMBER: &str = "nightingale";

fn fixture(contents: &[u8]) -> NamedTempFile {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join(MEMBER);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, contents).unwrap();
    fs::write(dir.path().join("nightingale.desktop"), b"unrelated").unwrap();
    let archive = NamedTempFile::new().unwrap();
    let mut tar = Command::new("/usr/bin/tar");
    #[cfg(target_os = "macos")]
    tar.args(["--format=zip", "-cf"]);
    #[cfg(not(target_os = "macos"))]
    tar.arg("-czf");
    let status = tar
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .current_dir(dir.path())
        .args(["-", "nightingale.desktop", MEMBER])
        .stdout(archive.as_file().try_clone().unwrap())
        .status()
        .unwrap();
    assert!(status.success());
    archive
}

#[test]
fn extracts_only_the_selected_member_up_to_the_exact_limit() {
    let archive = fixture(b"player");
    let mut output = NamedTempFile::new().unwrap();
    extract(&archive, MEMBER, output.as_file_mut(), 6).unwrap();
    assert_eq!(fs::read(output.path()).unwrap(), b"player");
}

#[test]
fn oversized_output_is_stopped_at_the_limit() {
    let archive = fixture(&vec![1; 1024 * 1024]);
    let mut output = tempfile::tempfile().unwrap();
    assert_eq!(
        extract(&archive, MEMBER, &mut output, 100),
        Err(Error::Integrity)
    );
    assert!(output.metadata().unwrap().len() <= 100);
}

#[test]
fn rejects_empty_missing_and_invalid_members() {
    let archive = fixture(b"");
    for member in [MEMBER, "missing", "*", "../nightingale", "/nightingale"] {
        let mut output = tempfile::tempfile().unwrap();
        assert_eq!(
            extract(&archive, member, &mut output, 1024),
            Err(Error::Integrity)
        );
        assert_eq!(output.metadata().unwrap().len(), 0);
    }
}

#[test]
fn rejects_substitution_of_the_verified_archive() {
    let archive = fixture(b"original");
    let other = fixture(b"replacement");
    fs::rename(other.path(), archive.path()).unwrap();
    let mut output = tempfile::tempfile().unwrap();
    assert!(extract(&archive, MEMBER, &mut output, 1024).is_err());
    assert_eq!(output.metadata().unwrap().len(), 0);
}

#[tokio::test]
async fn invalid_packaged_binary_leaves_the_original_and_no_staging_files() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("nightingale");
    fs::write(&target, b"old").unwrap();
    let (staged, mut output) =
        crate::updater::Prepared::create(target.clone(), "1.0.0".into()).unwrap();
    io::copy(&mut fixture(b"invalid").reopen().unwrap(), &mut output).unwrap();
    drop(output);

    let update = staged.unpack().unwrap();
    assert!(matches!(update.restart().await, Err(Error::Integrity)));
    assert_eq!(fs::read(target).unwrap(), b"old");
    assert_eq!(dir.path().read_dir().unwrap().count(), 1);
}
