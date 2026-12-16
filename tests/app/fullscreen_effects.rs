#![cfg(feature = "desktop-test")]

use super::*;
use crate::storage::LineEffects;
use iced::advanced::{Renderer as _, renderer::Headless};
use iced_renderer::wgpu::primitive::Renderer as _;

fn sample(age: f32) -> history::Sample {
    history::Sample {
        phases: [6.1 - age, 4.7 - 0.8 * age, 8.3 - 1.4 * age],
        bend: [0.65 - 0.1 * age, 0.45 + 0.07 * age, 0.3],
        audio: [0.62, 0.35 + 0.1 * age, 0.48, 0.85 - 0.15 * age],
    }
}

fn changed(a: &[u8], b: &[u8]) -> bool {
    // At least four 3×3 dots' worth of change beyond rounding noise.
    const MIN_PIXELS: usize = 36;
    let (a, _) = a.as_chunks::<4>();
    let (b, _) = b.as_chunks::<4>();
    a.iter()
        .zip(b)
        .filter(|(x, y)| (0..3).any(|i| x[i].abs_diff(y[i]) > 3))
        .take(MIN_PIXELS)
        .count()
        == MIN_PIXELS
}

#[tokio::test]
async fn line_effects_work_alone_together_and_after_reset() {
    let mut renderer = crate::app::ui::buttons::renderer().await;
    if renderer.name() != "wgpu" {
        return;
    }
    let bounds = Rectangle::with_size(iced::Size::new(448.0, 392.0));
    let mut render = |effects: LineEffects, spacing: f32| {
        let mut frame = grid().frame(&Motion::default(), bounds);
        frame.options.effects = effects;
        let current = sample(0.0);
        frame.phases = current.phases;
        frame.bend = current.bend;
        frame.audio = current.audio;
        frame.taps = std::array::from_fn(|i| sample((i + 1) as f32 * spacing));
        renderer.reset(bounds);
        renderer.draw_primitive(bounds, pipeline::Layer(Some(frame)));
        Headless::screenshot(&mut renderer, iced::Size::new(448, 392), 1.0, Color::BLACK)
    };

    let off = LineEffects::default();
    let original = render(off, 0.0);
    let mut combined = off;
    let mut check = |name: &str, enable: fn(&mut LineEffects)| {
        let mut solo = off;
        enable(&mut solo);
        enable(&mut combined);
        let frame = render(solo, 0.8);
        assert!(changed(&original, &frame), "{name} had no visible effect");
        if solo.trails > 0.0 || solo.echo > 0.0 {
            assert!(
                changed(&frame, &render(solo, 0.1)),
                "{name} ignored history"
            );
        }
    };
    check("blur", |e| e.blur = 0.7);
    check("bloom", |e| e.bloom = 0.7);
    check("outline", |e| e.outline = 0.7);
    check("sparkle", |e| e.sparkle = 0.7);
    check("trails", |e| e.trails = 0.7);
    check("echo", |e| e.echo = 0.7);
    check("prism", |e| e.prism = 0.7);
    check("spectrum", |e| e.spectrum = 0.7);
    check("mirror", |e| e.mirror = 0.7);
    check("twist", |e| e.twist = 0.7);
    check("pulse", |e| e.pulse = 0.7);
    check("glitch", |e| e.glitch = 0.7);
    check("thickness", |e| e.thickness = 0.5);
    check("spacing", |e| e.spacing = 1.8);
    check("vertical_gap", |e| e.vertical_gap = 0.8);
    check("detail", |e| e.detail = 1.7);

    // Both geometry and color must remain independently adjustable in the full mix.
    let mixed = render(combined, 0.8);
    let mut straight = combined;
    straight.twist = 0.0;
    let mut plain = combined;
    plain.spectrum = 0.0;
    assert!(changed(&mixed, &render(straight, 0.8)));
    assert!(changed(&mixed, &render(plain, 0.8)));
    assert!(original == render(off, 0.8));
}

// Measure the height of a single illuminated curve in three different parts
// of the window, so straightening a bend cannot pass as a small translation.
fn curve_heights(frame: &[u8]) -> [f32; 3] {
    std::array::from_fn(|i| {
        let mut light = 0.0;
        let mut moment = 0.0;
        for y in 0..700 {
            for x in 70 + 210 * i..210 + 210 * i {
                let weight = f32::from(frame[(y * 700 + x) * 4 + 1].saturating_sub(24));
                light += weight;
                moment += weight * y as f32;
            }
        }
        moment / light
    })
}

#[tokio::test]
async fn vertical_gap_starts_from_the_current_bends_and_offsets() {
    let mut renderer = crate::app::ui::buttons::renderer().await;
    if renderer.name() != "wgpu" {
        return;
    }
    let bounds = Rectangle::with_size(iced::Size::new(700.0, 700.0));
    let mut render = |band: usize, gap, fade| {
        let mut frame = grid().frame(&Motion::default(), bounds);
        let fx = &mut frame.options.effects;
        fx.vertical_gap = gap;
        for (i, line) in fx.lines.iter_mut().enumerate() {
            line.brightness = f32::from(i == band);
            line.offset = [0.02, -0.035, -0.01][i];
        }
        let current = sample(0.0);
        frame.phases = current.phases;
        frame.bend = current.bend;
        frame.audio = current.audio;
        frame.fade = fade;
        renderer.reset(bounds);
        renderer.draw_primitive(bounds, pipeline::Layer(Some(frame)));
        Headless::screenshot(&mut renderer, iced::Size::new(700, 700), 1.0, Color::BLACK)
    };
    for (band, direction) in [1.0, 0.0, -1.0].into_iter().enumerate() {
        for fade in [0.0, 1.0] {
            let original = render(band, 0.0, fade);
            let before = curve_heights(&original);
            for gap in [0.01, 0.1] {
                let frame = render(band, gap, fade);
                if band == 1 {
                    assert!(frame == original, "middle line moved at {gap}");
                }
                for (y, start) in curve_heights(&frame).into_iter().zip(before) {
                    let delta = y - start;
                    if band != 1 {
                        assert!(delta * direction > 0.0, "wrong direction at {gap}");
                    }
                    let expected = 700.0 * gap * 0.22 * direction;
                    assert!((delta - expected).abs() < 3.0, "{band} at {gap}: {delta}");
                }
            }
            assert!(render(band, 0.0, fade) == original);
        }
    }
}

#[tokio::test]
async fn vertical_gap_keeps_three_thick_bands_distinct_and_centered_during_fades() {
    let mut renderer = crate::app::ui::buttons::renderer().await;
    if renderer.name() != "wgpu" {
        return;
    }
    let bounds = Rectangle::with_size(iced::Size::new(700.0, 700.0));
    let mut render = |vertical_gap, fade| {
        let mut frame = grid().frame(&Motion::default(), bounds);
        frame.options.effects = LineEffects {
            thickness: 2.5,
            vertical_gap,
            pulse: 1.0,
            twist: 1.0,
            ..LineEffects::default()
        };
        frame.audio = [1.0; 4];
        frame.bend = [1.0; 3];
        frame.phases = sample(0.0).phases;
        frame.fade = fade;
        renderer.reset(bounds);
        renderer.draw_primitive(bounds, pipeline::Layer(Some(frame)));
        Headless::screenshot(&mut renderer, iced::Size::new(700, 700), 1.0, Color::BLACK)
    };

    let spread = render(1.0, 0.0);
    assert!(spread == render(1.0, 1.0));
    // At 76% the outer axes reach the former minimum gap for thick lines.
    let close = render(0.76, 1.0);
    let light = |pixels: &[u8], y: usize| {
        pixels[(y - 10) * 2800..(y + 10) * 2800]
            .iter()
            .step_by(4)
            .map(|&v| u32::from(v))
            .sum::<u32>()
    };
    for (frame, offset) in [(&spread, 245), (&close, 168)] {
        for side in [350 - offset, 350 + offset] {
            let valley = light(frame, (350 + side) / 2);
            assert!(light(frame, side) > 2 * valley, "outer line at {side}");
            assert!(light(frame, 350) > 2 * valley, "middle line at {offset}");
        }
    }
}
