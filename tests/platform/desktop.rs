use super::*;

#[test]
fn custom_frame_owns_decorations_and_close_requests() {
    let settings = window_settings().unwrap();
    assert!(!settings.decorations);
    assert!(settings.transparent);
    assert!(!settings.exit_on_close_request);
    assert!(settings.resizable);
}

#[cfg(windows)]
#[test]
fn only_fullscreen_overrides_the_native_window_corners() {
    use windows::Win32::Graphics::Dwm::{DWMWCP_DONOTROUND, DWMWCP_ROUND};

    assert_eq!(corner_preference(true), DWMWCP_DONOTROUND);
    assert_eq!(corner_preference(false), DWMWCP_ROUND);
}

#[test]
fn nightingale_sings_with_an_open_beak_and_a_musical_note() {
    let pixels = decode(APP_ICON).unwrap();
    assert_eq!(pixels.dimensions(), (256, 256));
    assert_eq!(pixels.get_pixel(34, 51)[3], 255);
    assert_eq!(pixels.get_pixel(98, 91).0, [16, 18, 117, 255]);
    assert_eq!(pixels.get_pixel(28, 95)[3], 255);
    assert_eq!(pixels.get_pixel(28, 112)[3], 0);
    assert_eq!(pixels.get_pixel(28, 127)[3], 255);
    assert_eq!(pixels.get_pixel(0, 0)[3], 0);
}

#[test]
fn tray_keeps_the_eye_and_wing_cutout_in_both_themes() {
    let (light, size) = tray_icon(true).unwrap().into_raw();
    let (dark, dark_size) = tray_icon(false).unwrap().into_raw();
    assert_eq!((size.width, size.height), (64, 64));
    assert_eq!(size, dark_size);
    let pixel = |x: usize, y: usize| &light.as_chunks::<4>().0[y * 64 + x];
    assert_eq!(pixel(0, 0)[3], 0);
    assert_eq!(pixel(14, 17), &[0, 0, 0, 255]);
    assert_eq!(pixel(26, 24)[3], 0);
    assert_eq!(pixel(31, 33), &[0, 0, 0, 255]);
    assert_eq!(pixel(39, 38)[3], 0);
    let mut edge = false;
    for (a, b) in light.as_chunks::<4>().0.iter().zip(dark.as_chunks::<4>().0) {
        assert_eq!(b, &[!a[0], !a[1], !a[2], a[3]]);
        assert_eq!([a[0], a[1]], [a[2]; 2]);
        edge |= a[0] > 200 && a[3] > 120;
    }
    assert_eq!(edge, cfg!(target_os = "linux"));
}

#[test]
fn desktop_windows_use_the_application_icon() {
    let settings = window_settings().unwrap();
    assert_eq!(settings.icon.is_some(), !cfg!(target_os = "macos"));
}

#[cfg(target_os = "linux")]
#[test]
fn window_identity_matches_the_desktop_entry() {
    let settings = window_settings().unwrap();
    let id = &settings.platform_specific.application_id;
    let entry = include_str!("../../scripts/packaging/nightingale.desktop");
    for key in ["Exec", "Icon", "StartupWMClass"] {
        let expected = format!("{key}={id}");
        assert!(entry.lines().any(|line| line == expected), "{expected}");
    }
}
