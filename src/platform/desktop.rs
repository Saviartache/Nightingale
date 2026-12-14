use iced::window;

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
        #[cfg(target_os = "linux")]
        platform_specific: window::settings::PlatformSpecific {
            application_id: env!("CARGO_PKG_NAME").to_owned(),
            ..Default::default()
        },
        ..Default::default()
    })
}
