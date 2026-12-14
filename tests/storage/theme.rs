use super::*;
use tempfile::tempdir;

#[test]
fn shared_theme_uses_the_kit_json_string_and_ignores_project_settings() {
    let root = tempdir().unwrap();
    let projects = root.path();
    let file = projects.join("Shared/theme.json");
    fs::write(projects.join("theme.json"), br#""Dark""#).unwrap();
    assert_eq!(load(projects).unwrap(), ThemeType::default());
    assert!(!file.exists());
    for &theme in ThemeType::ALL {
        save(projects, theme).unwrap();
        assert_eq!(
            fs::read_to_string(&file).unwrap(),
            format!(r#""{theme:?}""#)
        );
        assert_eq!(load(projects).unwrap(), theme);
    }
    let profile = crate::storage::Storage::at(projects.join(crate::storage::PROJECT_ID)).unwrap();
    profile
        .save_config(&crate::storage::Config::default())
        .unwrap();
    assert_eq!(load(projects).unwrap(), ThemeType::Dark);
    assert!(!profile.root.join("theme.json").exists());
}

#[test]
fn malformed_and_oversized_preferences_are_left_untouched() {
    let root = tempdir().unwrap();
    let projects = root.path();
    let file = projects.join("Shared/theme.json");
    fs::create_dir(projects.join("Shared")).unwrap();
    for data in [r#""Unknown""#, "{}", &" ".repeat(512)] {
        fs::write(&file, data).unwrap();
        assert_eq!(load(projects).unwrap(), ThemeType::default());
        assert_eq!(fs::read_to_string(&file).unwrap(), data);
    }
}

#[cfg(unix)]
#[test]
fn shared_preferences_reject_redirected_files_and_directories() {
    use std::os::unix::fs::symlink;
    let root = tempdir().unwrap();
    let other = tempdir().unwrap();
    let external = other.path().join("theme.json");
    fs::write(&external, br#""Dark""#).unwrap();
    let shared = root.path().join("Shared");
    symlink(other.path(), &shared).unwrap();
    assert!(load(root.path()).is_err());
    assert!(save(root.path(), ThemeType::LightGreen).is_err());
    fs::remove_file(&shared).unwrap();
    fs::create_dir(&shared).unwrap();
    symlink(&external, shared.join("theme.json")).unwrap();
    assert!(load(root.path()).is_err());
    assert!(save(root.path(), ThemeType::LightGreen).is_err());
    assert_eq!(fs::read(&external).unwrap(), br#""Dark""#);
}
