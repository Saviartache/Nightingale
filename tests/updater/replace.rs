use super::*;
use std::io::Write;
use tempfile::{NamedTempFile, tempdir};

fn staged(dir: &Path) -> TempPath {
    let mut file = NamedTempFile::new_in(dir).unwrap();
    file.write_all(b"new").unwrap();
    file.into_temp_path()
}

#[test]
fn commits_verified_file_without_touching_unrelated_siblings() {
    let dir = tempdir().unwrap();
    let target = dir.path().join("My Player.exe");
    fs::write(&target, b"old").unwrap();
    for extension in ["old", "new"] {
        fs::write(target.with_added_extension(extension), b"unrelated").unwrap();
    }

    let installed = install(&target, staged(dir.path())).unwrap();
    assert_eq!(fs::read(&target).unwrap(), b"new");
    installed.finish();

    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 3);
    for extension in ["old", "new"] {
        let sibling = target.with_added_extension(extension);
        assert_eq!(fs::read(sibling).unwrap(), b"unrelated");
    }
}

#[test]
fn launch_failure_recovers_original_executable() {
    let dir = tempdir().unwrap();
    let target = dir.path().join("Nightingale.exe");
    fs::write(&target, b"old").unwrap();
    let installed = install(&target, staged(dir.path())).unwrap();

    installed.rollback().unwrap();

    assert_eq!(fs::read(&target).unwrap(), b"old");
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn missing_target_never_installs_a_new_executable() {
    let dir = tempdir().unwrap();
    let target = dir.path().join("missing");
    assert!(install(&target, staged(dir.path())).is_err());
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[cfg(unix)]
#[test]
fn preserves_execution_permissions_but_strips_special_bits() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempdir().unwrap();
    let target = dir.path().join("Nightingale");
    fs::write(&target, b"old").unwrap();
    fs::set_permissions(&target, fs::Permissions::from_mode(0o6750)).unwrap();

    install(&target, staged(dir.path())).unwrap().finish();

    let mode = target.metadata().unwrap().permissions().mode();
    assert_eq!(mode & 0o7777, 0o750);
}

#[cfg(unix)]
#[test]
fn rejects_symlink_substitution() {
    use std::os::unix::fs::symlink;

    let dir = tempdir().unwrap();
    let target = dir.path().join("Nightingale");
    let other = dir.path().join("other");
    fs::write(&other, b"unrelated").unwrap();
    symlink(&other, &target).unwrap();
    assert!(install(&target, staged(dir.path())).is_err());
    assert!(target.is_symlink());

    fs::remove_file(&target).unwrap();
    fs::write(&target, b"old").unwrap();
    let fresh = staged(dir.path());
    fs::remove_file(&fresh).unwrap();
    symlink(&other, &fresh).unwrap();
    assert!(install(&target, fresh).is_err());
    assert_eq!(fs::read(&target).unwrap(), b"old");
    assert_eq!(fs::read(&other).unwrap(), b"unrelated");
}

#[test]
fn windows_cleanup_reclaims_empty_backups_and_keeps_unrelated_files() {
    let dir = tempdir().unwrap();
    let target = dir.path().join("Nightingale.exe");
    let backup = backup_dir(&target);
    fs::create_dir(&backup).unwrap();
    fs::write(backup.join("user-file"), b"keep").unwrap();
    cleanup(&target);
    assert_eq!(fs::read(backup.join("user-file")).unwrap(), b"keep");
    fs::remove_file(backup.join("user-file")).unwrap();
    cleanup(&target);
    assert!(!backup.exists());
}

#[test]
fn windows_restores_the_original_if_publishing_fails() {
    let dir = tempdir().unwrap();
    let target = dir.path().join("Nightingale.exe");
    fs::write(&target, b"old").unwrap();
    let fresh = staged(dir.path());
    fs::remove_file(&fresh).unwrap();

    assert!(swap_windows(&target, fresh).is_err());
    assert_eq!(fs::read(&target).unwrap(), b"old");
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn windows_reserves_the_backup_before_moving_the_executable() {
    let dir = tempdir().unwrap();
    let target = dir.path().join("Nightingale.exe");
    fs::write(&target, b"old").unwrap();
    swap_windows(&target, staged(dir.path())).unwrap();

    assert!(swap_windows(&target, staged(dir.path())).is_err());
    assert_eq!(fs::read(&target).unwrap(), b"new");

    cleanup(&target);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}
