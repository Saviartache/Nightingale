use super::soften;
use ::image::{Rgba, RgbaImage};

const PINK: [u8; 4] = [240, 16, 164, 255];

#[test]
fn follows_noisy_background_around_the_subject_but_not_inside_its_outline() {
    let image = RgbaImage::from_fn(128, 128, |x, y| {
        let noise = ((x * 19 + y * 31) % 11) as u8;
        Rgba(match x.abs_diff(64).max(y.abs_diff(64)) {
            0..=17 => PINK,
            18 => [245, 245, 245, 255],
            _ => [235 + noise, 16, 169 - noise, 255],
        })
    });
    let output = soften(&image, 128).unwrap();
    let masked = RgbaImage::from_raw(128, 128, output).unwrap();
    for (x, y, px) in image.enumerate_pixels() {
        let next = masked[(x, y)];
        if x.abs_diff(64).max(y.abs_diff(64)) <= 18 {
            assert_eq!(next, *px);
        } else {
            assert_eq!(px.0[..3], next.0[..3]);
            assert!(next[3] < 64);
        }
    }
}

#[test]
fn thin_frames_gradients_and_mixed_edges_are_not_backgrounds() {
    let frame = RgbaImage::from_fn(64, 64, |x, y| {
        let border = x.min(y).min(63 - x.max(y));
        Rgba(if border < 8 { PINK } else { [255; 4] })
    });
    let gradient = RgbaImage::from_fn(64, 64, |x, y| {
        let border = x.min(y).min(63 - x.max(y));
        Rgba([240, 16 + 4 * border as u8, 164, 255])
    });
    let mixed = RgbaImage::from_fn(64, 64, |x, _| Rgba(if x < 32 { PINK } else { [255; 4] }));
    for image in [frame, gradient, mixed] {
        assert!(soften(&image, 64).is_none());
    }
}

#[test]
fn respects_existing_transparency_and_preserves_partial_edges() {
    for color in [[18, 19, 20, 255], [255, 255, 255, 0], [255, 255, 255, 200]] {
        assert!(soften(&color.repeat(32 * 32), 32).is_none());
    }
    let mut image = RgbaImage::from_pixel(32, 32, Rgba(PINK));
    image[(14, 14)] = Rgba([240, 16, 164, 90]);
    image[(15, 14)] = Rgba([240, 40, 164, 255]);
    let output = soften(&image, 32).unwrap();
    let masked = RgbaImage::from_raw(32, 32, output).unwrap();
    assert_eq!(masked[(14, 14)], image[(14, 14)]);
    assert!(masked[(15, 14)][3] > masked[(0, 0)][3]);
    assert!(masked[(15, 14)][3] < 255);
}
