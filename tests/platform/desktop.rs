use super::*;

#[test]
fn embedded_icon_is_square_and_visible() {
    let pixels = icon_pixels().unwrap();
    assert_eq!(pixels.width(), pixels.height());
    assert!(pixels.pixels().any(|pixel| pixel[3] != 0));
}

#[test]
fn desktop_windows_use_the_application_icon() {
    let settings = window_settings().unwrap();
    assert_eq!(settings.icon.is_some(), !cfg!(target_os = "macos"));
}

#[cfg(target_os = "linux")]
#[test]
fn window_identity_matches_the_desktop_entry() {
    let id = window_settings().unwrap().platform_specific.application_id;
    let entry = include_str!("../../scripts/packaging/nightingale.desktop");
    for key in ["Exec", "Icon", "StartupWMClass"] {
        let expected = format!("{key}={id}");
        assert!(entry.lines().any(|line| line == expected), "{expected}");
    }
}
