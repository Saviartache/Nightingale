use super::*;
use std::fs;

#[tokio::test]
async fn invalid_executable_is_rejected_before_launch() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("player.exe");
    let staged = Prepared::fixture(target.clone()).await;
    assert!(matches!(staged.restart().await, Err(Error::Integrity)));
    assert_eq!(fs::read(target).unwrap(), b"old");
    assert_eq!(dir.path().read_dir().unwrap().count(), 1);
}

#[tokio::test]
async fn replacement_during_download_is_not_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("player.exe");
    let staged = Prepared::fixture(target.clone()).await;
    fs::rename(&target, dir.path().join("previous")).unwrap();
    fs::write(&target, b"other build").unwrap();
    assert!(matches!(staged.restart().await, Err(Error::Busy)));
    assert_eq!(fs::read(target).unwrap(), b"other build");
}

#[cfg(unix)]
#[tokio::test]
async fn substituted_staging_file_is_never_installed() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("player");
    let staged = Prepared::fixture(target.clone()).await;
    fs::remove_file(staged.fresh.path()).unwrap();
    fs::write(staged.fresh.path(), b"bad").unwrap();
    assert!(matches!(staged.restart().await, Err(Error::Integrity)));
    assert_eq!(fs::read(target).unwrap(), b"old");
}

#[cfg(unix)]
#[test]
fn unconfirmed_process_triggers_rollback() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("My Player");
    fs::write(&target, b"old").unwrap();
    let (staged, mut output) = Prepared::create(target.clone(), "1.0.0".into()).unwrap();
    let mut executable = File::open("/usr/bin/true").unwrap();
    std::io::copy(&mut executable, &mut output).unwrap();
    output.sync_all().unwrap();
    drop(output);
    assert!(matches!(staged.install(), Err(Error::Restart)));
    assert_eq!(dir.path().read_dir().unwrap().count(), 1);
    assert_eq!(fs::read(target).unwrap(), b"old");
}
