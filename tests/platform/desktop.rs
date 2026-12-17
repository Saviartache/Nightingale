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
fn nightingale_wears_headphones_and_keeps_both_eyes_open() {
    let pixels = decode(APP_ICON).unwrap();
    assert_eq!(pixels.dimensions(), (256, 256));
    for x in [89, 167] {
        assert_eq!(pixels.get_pixel(x, 146).0, [16, 18, 117, 255]);
        assert_eq!(pixels.get_pixel(x - 6, 140).0, [255; 4]);
    }
    for x in [25, 231] {
        let pad = pixels.get_pixel(x, 151);
        assert!(pad[1] > 170 && pad[2] > 200 && pad[3] == 255);
    }
    assert_eq!(pixels.get_pixel(128, 16)[3], 255);
    assert_eq!(pixels.get_pixel(128, 37)[3], 0);
    assert_eq!(pixels.get_pixel(0, 0)[3], 0);
}

#[test]
fn tray_keeps_the_eyes_beak_and_headband_in_both_themes() {
    let (light, size) = tray_icon(true).unwrap().into_raw();
    let (dark, dark_size) = tray_icon(false).unwrap().into_raw();
    assert_eq!((size.width, size.height), (64, 64));
    assert_eq!(size, dark_size);
    let pixel = |x: usize, y: usize| &light.as_chunks::<4>().0[y * 64 + x];
    assert_eq!(pixel(0, 0)[3], 0);
    assert_eq!(pixel(32, 10), &[0, 0, 0, 255]);
    assert_eq!(pixel(32, 15)[3], 0);
    assert_eq!(pixel(32, 28), &[0, 0, 0, 255]);
    for x in [25, 39] {
        assert_eq!(pixel(x, 35)[3], 0);
    }
    assert_eq!(pixel(32, 42)[3], 0);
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
