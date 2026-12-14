use super::Handle;
use image::{DynamicImage, GenericImageView, ImageReader, Limits, RgbaImage, imageops};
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

pub(super) fn image(bytes: &[u8], large: bool, remote: bool) -> Option<Decoded> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    let image = reader.decode().ok()?;
    let (w, h) = image.dimensions();
    let side = if remote && letterboxed(&image) {
        w * 9 / 16
    } else {
        w.min(h)
    };
    if side == 0 {
        return None;
    }
    let crop = image.view((w - side) / 2, (h - side) / 2, side, side);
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

// Some video covers are 16:9 frames inside a 4:3 thumbnail.
fn letterboxed(image: &DynamicImage) -> bool {
    let (w, h) = image.dimensions();
    if w < 64 || w * 3 != h * 4 {
        return false;
    }
    [h / 16, h - h / 16 - 1].into_iter().all(|y| {
        (1..16).all(|i| {
            image.get_pixel(w * i / 16, y).0[..3]
                .iter()
                .all(|&v| v < 24)
        })
    })
}
