use iced::{Size, window};
use uikit::window::{HEADER_HEIGHT, frame};
#[cfg(windows)]
use windows::Win32::Graphics::Dwm::{DWM_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND};

pub(crate) const DEFAULT_SIZE: Size = Size::new(1150.0, 770.0 + HEADER_HEIGHT);
pub(crate) const MIN_SIZE: Size = Size::new(900.0, 570.0 + HEADER_HEIGHT);
pub(crate) const MINI_HEAD: f32 = 113.0;
pub(crate) const MINI_EQ: f32 = 116.0;
pub(crate) const MINI_SIZE: Size = Size::new(342.0, 525.0);
pub(crate) const MINI_MIN_SIZE: Size = Size::new(330.0, 400.0);
pub(crate) const SUPER_MINI_SIZE: Size = Size::new(350.0, 30.0);

#[cfg(test)]
#[path = "../../tests/platform/desktop.rs"]
mod tests;

const APP_ICON: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/icon.png"));
const TRAY_ICON: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/tray.png"));

pub(crate) fn tray_icon(light: bool) -> Result<window::Icon, iced::Error> {
    let mut pixels = decode(TRAY_ICON)?;
    if !light {
        image::imageops::invert(&mut pixels);
    }
    icon(pixels)
}

fn decode(png: &[u8]) -> Result<image::RgbaImage, iced::Error> {
    image::load_from_memory_with_format(png, image::ImageFormat::Png)
        .map(image::DynamicImage::into_rgba8)
        .map_err(|e| iced::Error::WindowCreationFailed(e.into()))
}

fn icon(pixels: image::RgbaImage) -> Result<window::Icon, iced::Error> {
    let (width, height) = pixels.dimensions();
    window::icon::from_rgba(pixels.into_raw(), width, height)
        .map_err(|e| iced::Error::WindowCreationFailed(e.into()))
}

pub(crate) fn window_settings() -> Result<window::Settings, iced::Error> {
    // macOS берёт значок из .app для всего процесса.
    let icon = if cfg!(target_os = "macos") {
        None
    } else {
        Some(icon(decode(APP_ICON)?)?)
    };
    Ok(window::Settings {
        icon,
        size: frame::outer(DEFAULT_SIZE),
        min_size: Some(frame::outer(MIN_SIZE)),
        decorations: false,
        transparent: true,
        exit_on_close_request: false,
        #[cfg(target_os = "linux")]
        platform_specific: window::settings::PlatformSpecific {
            application_id: env!("CARGO_PKG_NAME").to_owned(),
            ..frame::platform()
        },
        #[cfg(not(target_os = "linux"))]
        platform_specific: frame::platform(),
        ..Default::default()
    })
}

#[cfg(windows)]
fn corner_preference(fullscreen: bool) -> DWM_WINDOW_CORNER_PREFERENCE {
    if fullscreen {
        DWMWCP_DONOTROUND
    } else {
        DWM_WINDOW_CORNER_PREFERENCE(frame::platform().corner_preference as i32)
    }
}

#[cfg(windows)]
pub(crate) fn set_corners(id: window::Id, fullscreen: bool) -> iced::Task<()> {
    use window::raw_window_handle::RawWindowHandle;
    use windows::Win32::Foundation::{E_INVALIDARG, HWND};
    use windows::Win32::Graphics::Dwm::{DWMWA_WINDOW_CORNER_PREFERENCE, DwmSetWindowAttribute};

    window::run(id, move |window| {
        let Ok(RawWindowHandle::Win32(handle)) = window.window_handle().map(|h| h.as_raw()) else {
            return;
        };
        let preference = corner_preference(fullscreen);
        // SAFETY: window::run lends a live HWND and DWM reads the typed value synchronously.
        #[expect(unsafe_code, reason = "Win32 window corner preference")]
        let result = unsafe {
            DwmSetWindowAttribute(
                HWND(handle.hwnd.get() as *mut _),
                DWMWA_WINDOW_CORNER_PREFERENCE,
                std::ptr::from_ref(&preference).cast(),
                size_of_val(&preference) as u32,
            )
        };
        // Windows versions before 11 have square corners and reject this attribute.
        if let Err(error) = result
            && error.code() != E_INVALIDARG
        {
            eprintln!(
                r#"{{"event":"window_corners_failed","code":{}}}"#,
                error.code().0
            );
        }
    })
}
