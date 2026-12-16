use super::soften;
use ::image::{Rgba, RgbaImage};

const PINK: [u8; 4] = [240, 16, 164, 255];

#[test]
fn light_subject_connected_to_the_backdrop_recovers_towards_the_center() {
    let paper = [237, 224, 219, 255];
    let cheek = [251, 235, 220, 255];
    let image = RgbaImage::from_fn(128, 128, |x, y| {
        Rgba(match (x, y) {
            (40..=81, 40..=80) if y != 64 => cheek,
            (68..=78, 64) | (60..=88, 30..=39) | (27..=98, 81..=112) => [14, 11, 9, 255],
            _ => paper,
        })
    });
    let masked = RgbaImage::from_raw(128, 128, soften(&image, 128).unwrap()).unwrap();
    let alpha = |x, y| masked[(x, y)][3];
    assert!(alpha(8, 64) < 64);
    assert!(alpha(64, 64) > 225);
    assert!(alpha(50, 58) > 210 && alpha(55, 45) > 195);
    assert!(alpha(32, 64) < alpha(48, 64));
    for x in 1..=64 {
        assert!(alpha(x, 64).abs_diff(alpha(x - 1, 64)) <= 16);
    }
    for (x, y, px) in image.enumerate_pixels() {
        assert_eq!(px.0[..3], masked[(x, y)].0[..3]);
        assert!(masked[(x, y)][3] <= px[3]);
    }
}

#[test]
fn solid_fields_do_not_gain_a_bright_disc_in_the_center() {
    for color in [PINK, [250, 245, 241, 255]] {
        let output = soften(&color.repeat(128 * 128), 128).unwrap();
        assert!(output.as_chunks::<4>().0.iter().all(|p| p[3] < 64));
    }
    let footer = RgbaImage::from_fn(128, 128, |_, y| {
        Rgba(if y < 100 {
            [250, 245, 241, 255]
        } else {
            [0, 0, 0, 255]
        })
    });
    let output = soften(&footer, 128).unwrap();
    assert!(output[(64 * 128 + 64) * 4 + 3] < 64);
}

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
