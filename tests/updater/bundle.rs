use super::*;
use std::io::Write;

fn signed_app(root: &Path, label: &[u8]) -> PathBuf {
    let app = root.join("Nightingale.app");
    let contents = app.join("Contents");
    fs::create_dir_all(contents.join("MacOS")).unwrap();
    fs::create_dir_all(contents.join("Resources")).unwrap();
    fs::copy("/usr/bin/true", root.join(EXECUTABLE)).unwrap();
    fs::copy("scripts/packaging/Info.plist", contents.join("Info.plist")).unwrap();
    fs::write(contents.join("Resources/nightingale.icns"), b"icon").unwrap();
    fs::write(contents.join("Resources/FONT-LICENSE.md"), label).unwrap();
    let status = Command::new("/usr/bin/codesign")
        .args(["--force", "--sign", "-"])
        .arg(&app)
        .status()
        .unwrap();
    assert!(status.success());
    app
}

fn archive(app: &Path) -> NamedTempFile {
    let mut zip = NamedTempFile::new().unwrap();
    let output = Command::new("/usr/bin/ditto")
        .args(["-c", "-k", "--norsrc", "--keepParent"])
        .arg(app)
        .arg("-")
        .output()
        .unwrap();
    assert!(output.status.success());
    zip.write_all(&output.stdout).unwrap();
    zip
}

#[test]
fn recognizes_only_the_main_application_executable() {
    let app = Path::new("/Applications/My Player.app");
    assert_eq!(root(&app.join("Contents/MacOS/Nightingale")), Some(app));
    assert_eq!(root(&app.join("Contents/MacOS/Other")), None);
    assert_eq!(root(Path::new("/tmp/Contents/MacOS/Nightingale")), None);
    assert_eq!(root(Path::new("/tmp/Nightingale")), None);
}

#[test]
fn updates_signed_resources_and_rolls_back_the_whole_app_on_failure() {
    let dir = tempfile::tempdir().unwrap();
    let app = signed_app(dir.path(), b"old");
    let source = tempfile::tempdir().unwrap();
    let zip = archive(&signed_app(source.path(), b"new"));
    let resource = app.join("Contents/Resources/FONT-LICENSE.md");
    let update = Bundle::prepare(&app, &zip).unwrap();
    let result = update.install(|| {
        assert_eq!(fs::read(&resource)?, b"new");
        Err::<(), _>(io::Error::other("failed to launch"))
    });
    assert_eq!(result, Err(Error::Restart));
    assert_eq!(fs::read(&resource).unwrap(), b"old");
    verify(&app).unwrap();
    let update = Bundle::prepare(&app, &zip).unwrap();
    update.install(|| Ok(())).unwrap();
    assert_eq!(fs::read(&resource).unwrap(), b"new");
    verify(&app).unwrap();
    assert_eq!(dir.path().read_dir().unwrap().count(), 1);
}

#[test]
fn rejects_modified_resources_before_touching_the_installed_app() {
    let dir = tempfile::tempdir().unwrap();
    let app = signed_app(dir.path(), b"old");
    let source = tempfile::tempdir().unwrap();
    let candidate = signed_app(source.path(), b"new");
    fs::write(
        candidate.join("Contents/Resources/nightingale.icns"),
        b"bad",
    )
    .unwrap();
    assert!(matches!(
        Bundle::prepare(&app, &archive(&candidate)),
        Err(Error::Integrity)
    ));
    verify(&app).unwrap();
    assert_eq!(dir.path().read_dir().unwrap().count(), 1);
}
