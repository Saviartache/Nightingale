#[cfg(test)]
#[path = "../../../../../tests/app/fullscreen_matte.rs"]
mod tests;

const OPAQUE: u8 = 224;
const FLAT: u8 = 12;
const TOLERANCE: u8 = 32;

// Only the grid texture gets a softer alpha. The original and the hover image
// share an unmodified handle. The uploader bounds the thumbnail to 128².
pub(super) fn soften(rgba: &[u8], side: usize) -> Option<Vec<u8>> {
    // The blurred 8×8 color preview has no reliable object boundaries.
    if side < 16 {
        return None;
    }
    let original = rgba.as_chunks::<4>().0;
    let color = border_color(original, side)?;
    let mut result = rgba.to_vec();
    let pixels = result.as_chunks_mut::<4>().0;
    let mut pending = Vec::with_capacity(pixels.len());
    let mut visit = |i: usize, pending: &mut Vec<u16>| {
        let pixel = &mut pixels[i];
        if pixel[3] < OPAQUE {
            return;
        }
        // Compare with the fixed border color, never with the previous pixel:
        // a gradual change of shade must not lead the fill into the artwork.
        let delta = distance(*pixel, color);
        if delta <= TOLERANCE {
            // Alpha 44..204 also marks visited pixels. Keep antialiased edges.
            pixel[3] = 44 + 8 * delta.saturating_sub(FLAT);
            pending.push(i as u16);
        }
    };
    for i in border(side) {
        visit(i, &mut pending);
    }
    let middle_inset = side / 4;
    let core_inset = side * 3 / 8;
    let mut head = 0;
    let mut middle = 0;
    let mut core = 0;
    while head < pending.len() {
        let i = usize::from(pending[head]);
        head += 1;
        let (x, y) = (i % side, i / side);
        let depth = x.min(y).min(side - 1 - x.max(y));
        middle += usize::from(depth >= middle_inset);
        core += usize::from(depth >= core_inset);
        if x > 0 {
            visit(i - 1, &mut pending);
        }
        if x + 1 < side {
            visit(i + 1, &mut pending);
        }
        if y > 0 {
            visit(i - side, &mut pending);
        }
        if y + 1 < side {
            visit(i + side, &mut pending);
        }
    }
    // A decorative frame should not become transparent.
    if head * 4 < pixels.len() || middle == 0 {
        return None;
    }
    // Restore only if the fill reaches the central quarter of the image
    // and there is a subject in the surrounding half. Uniform fields and
    // backgrounds outside a closed outline should stay transparent.
    let reach = core as f32 / (side - 2 * core_inset).pow(2) as f32;
    let subject = 1.0 - middle as f32 / (side - 2 * middle_inset).pow(2) as f32;
    let strength = (reach * 10.0).min(1.0) * (subject * 6.0).min(1.0);
    if strength > 0.0 {
        restore_subject(pixels, original, &pending, side, strength);
    }
    Some(result)
}

fn restore_subject(
    pixels: &mut [[u8; 4]],
    original: &[[u8; 4]],
    connected: &[u16],
    side: usize,
    strength: f32,
) {
    let center = (side - 1) as f32 * 0.5;
    let scale = 1.0 / (side * side) as f32;
    for &index in connected {
        let i = usize::from(index);
        let dx = (i % side) as f32 - center;
        let dy = (i / side) as f32 - center;
        let radius_sq = (dx * dx + dy * dy) * scale;
        let t = ((0.11 - radius_sq) / 0.10).clamp(0.0, 1.0);
        let protection = strength * t * t * (3.0 - 2.0 * t);
        let alpha = &mut pixels[i][3];
        *alpha += (f32::from(original[i][3] - *alpha) * protection).round() as u8;
    }
}

fn border(side: usize) -> impl Iterator<Item = usize> {
    let bottom = side * (side - 1);
    (0..side)
        .flat_map(move |x| [x, bottom + x])
        .chain((1..side - 1).flat_map(move |y| [y * side, y * side + side - 1]))
}

fn distance([r, g, b, _]: [u8; 4], color: [u8; 3]) -> u8 {
    r.abs_diff(color[0])
        .max(g.abs_diff(color[1]))
        .max(b.abs_diff(color[2]))
}

fn border_color(pixels: &[[u8; 4]], side: usize) -> Option<[u8; 3]> {
    let mut bins = [[0_u16; 256]; 3];
    let mut count = 0;
    for i in border(side) {
        let [r, g, b, alpha] = pixels[i];
        if alpha >= OPAQUE {
            bins[0][usize::from(r)] += 1;
            bins[1][usize::from(g)] += 1;
            bins[2][usize::from(b)] += 1;
            count += 1;
        }
    }
    let required = (side - 1) * 4 * 3 / 5;
    if count < required {
        return None;
    }
    let median = bins.map(|bins| {
        let mut total = 0;
        bins.into_iter()
            .position(|n| {
                total += usize::from(n);
                total > count / 2
            })
            .unwrap() as u8
    });
    if median.into_iter().max()? < 128 {
        return None;
    }
    let matches = border(side)
        .filter(|&i| pixels[i][3] >= OPAQUE && distance(pixels[i], median) <= FLAT)
        .count();
    (matches >= required).then_some(median)
}
