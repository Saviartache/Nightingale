use super::Handle;
use super::trim;
use image::{GenericImageView, ImageReader, Limits, RgbaImage, imageops};
use std::io::Cursor;

pub(super) const PREVIEW: u32 = 8;
const ICON: u32 = 128;
const FULL: u32 = 1024;

#[derive(Clone)]
pub(super) struct Decoded {
    pub(super) preview: Vec<u8>,
    pub(super) icon: Handle,
    pub(super) large: Option<Handle>,
}

pub(super) fn image(bytes: &[u8], large: bool) -> Option<Decoded> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    let image = reader.decode().ok()?;
    let [left, top, right, bottom] = trim::content(&image);
    let (w, h) = (right - left, bottom - top);
    let side = w.min(h);
    if side == 0 {
        return None;
    }
    let crop = image.view(left + (w - side) / 2, top + (h - side) / 2, side, side);
    let target = side.min(if large { FULL } else { ICON });
    let display = imageops::thumbnail(&*crop, target, target);
    let (icon, full) = if target > ICON {
        (
            imageops::thumbnail(&display, ICON, ICON),
            Some(handle(display)),
        )
    } else {
        (display, None)
    };
    let preview = imageops::blur(&imageops::thumbnail(&icon, PREVIEW, PREVIEW), 1.0);
    let icon = handle(icon);
    Some(Decoded {
        preview: preview.into_raw(),
        large: large.then(|| full.unwrap_or_else(|| icon.clone())),
        icon,
    })
}

fn handle(rgba: RgbaImage) -> Handle {
    Handle::from_rgba(rgba.width(), rgba.height(), rgba.into_raw())
}
