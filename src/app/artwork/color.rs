use uikit::Color;

const SECTORS: usize = 24;

pub(super) fn accent(pixels: &[u8]) -> Option<Color> {
    let mut hues = [[0.0_f32; 4]; SECTORS];
    let mut visible = false;
    for pixel in pixels.as_chunks::<4>().0 {
        let [r, g, b, alpha] = pixel.map(f32::from);
        if alpha == 0.0 {
            continue;
        }
        visible = true;
        let peak = r.max(g).max(b);
        let chroma = peak - r.min(g).min(b);
        if chroma < 6.0 {
            continue;
        }
        let hue = if peak == r {
            6.0 + (g - b) / chroma
        } else if peak == g {
            2.0 + (b - r) / chroma
        } else {
            4.0 + (r - g) / chroma
        };
        // Overlapping 30° windows keep nearby hues together across bin edges.
        let sector = (hue * (SECTORS / 6) as f32) as usize % SECTORS;
        let weight = chroma * alpha;
        for index in [sector, (sector + 1) % SECTORS] {
            let bin = &mut hues[index];
            bin[0] += weight;
            bin[1] += r * weight;
            bin[2] += g * weight;
            bin[3] += b * weight;
        }
    }
    let &[_, r, g, b] = hues.iter().max_by(|a, b| a[0].total_cmp(&b[0]))?;
    let peak = r.max(g).max(b);
    if peak == 0.0 {
        return visible.then_some(Color::WHITE);
    }
    Some(Color::from_rgb(r / peak, g / peak, b / peak))
}
