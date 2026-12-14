use iced::{Size, window};
use uikit::window::{HEADER_HEIGHT, frame};

pub(crate) const DEFAULT_SIZE: Size = Size::new(1150.0, 770.0 + HEADER_HEIGHT);
pub(crate) const MIN_SIZE: Size = Size::new(900.0, 570.0 + HEADER_HEIGHT);
pub(crate) const MINI_SIZE: Size = Size::new(540.0, 154.0 + HEADER_HEIGHT);
pub(crate) const MINI_MIN_SIZE: Size = Size::new(470.0, 144.0 + HEADER_HEIGHT);

#[cfg(test)]
#[path = "../../tests/platform/desktop.rs"]
mod tests;

fn icon_pixels() -> image::ImageResult<image::RgbaImage> {
    let png = include_bytes!(concat!(env!("OUT_DIR"), "/icon.png"));
    Ok(image::load_from_memory_with_format(png, image::ImageFormat::Png)?.into_rgba8())
}

pub(crate) fn window_settings() -> Result<window::Settings, iced::Error> {
    // macOS берёт значок из .app для всего процесса.
    let icon = if cfg!(target_os = "macos") {
        None
    } else {
        let pixels = icon_pixels().map_err(|e| iced::Error::WindowCreationFailed(e.into()))?;
        let (width, height) = pixels.dimensions();
        let icon = window::icon::from_rgba(pixels.into_raw(), width, height)
            .map_err(|e| iced::Error::WindowCreationFailed(e.into()))?;
        Some(icon)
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
