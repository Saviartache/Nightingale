use image::{DynamicImage, GenericImageView};
use std::ops::Range;

const MIN_SIDE: u32 = 16;
const SAMPLES: u32 = 256;
const TOLERANCE: u8 = 20;

/// Bounds `[left, top, right, bottom]` without solid borders. A run reaching a
/// quarter of the side is background rather than a frame and stays intact.
pub(super) fn content(image: &DynamicImage) -> [u32; 4] {
    let (w, h) = image.dimensions();
    let mut bounds = [0, 0, w, h];
    if w.min(h) < MIN_SIDE {
        return bounds;
    }
    // The second pass ignores corners that belong to the opposite border.
    for _ in 0..2 {
        let [left, top, right, bottom] = bounds;
        bounds = [
            solid(image, 0..w / 4, top..bottom, false),
            solid(image, 0..h / 4, left..right, true),
            w - solid(image, (w - w / 4..w).rev(), top..bottom, false),
            h - solid(image, (h - h / 4..h).rev(), left..right, true),
        ];
    }
    bounds
}

/// Number of uniform lines from the outer edge inward, or zero when the run hits the limit.
fn solid(
    image: &DynamicImage,
    lines: impl ExactSizeIterator<Item = u32> + Clone,
    span: Range<u32>,
    rows: bool,
) -> u32 {
    let at = |line, i| {
        let (x, y) = if rows { (i, line) } else { (line, i) };
        image.get_pixel(x, y).0
    };
    let limit = lines.len();
    let Some(outer) = lines.clone().next() else {
        return 0;
    };
    let step = (span.len() as u32 / SAMPLES).max(1) as usize;
    let reference = at(outer, span.start);
    let count = lines
        .take_while(|&line| {
            span.clone()
                .step_by(step)
                .all(|i| near(at(line, i), reference))
        })
        .count();
    if count == limit { 0 } else { count as u32 }
}

fn near(a: [u8; 4], b: [u8; 4]) -> bool {
    a.iter().zip(b).all(|(&a, b)| a.abs_diff(b) <= TOLERANCE)
}
