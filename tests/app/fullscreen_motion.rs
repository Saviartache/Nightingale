#[path = "fullscreen_effects.rs"]
mod effects;

use super::*;
use iced::widget::shader::Program;

const BOUNDS: Rectangle = Rectangle {
    x: 32.0,
    y: 48.0,
    width: 800.0,
    height: 600.0,
};

fn grid() -> Grid {
    Grid {
        cover: None,
        slot: album::Slot::default(),
        levels: Levels::default(),
        revision: 1,
        accent: None,
        options: PixelGrid {
            speed: 0.0,
            ..Default::default()
        },
        corner: 0.0,
        queue: false,
    }
}

#[test]
fn delayed_lines_follow_motion_and_clear_on_track_changes_and_reset() {
    let mut grid = grid();
    grid.options.speed = 1.0;
    let mut state = Motion::default();
    let start = Instant::now();
    state.advance(start, &grid, BOUNDS);
    state.advance(start + INTERVAL, &grid, BOUNDS);
    assert_eq!(state.history.taps(180), [history::Sample::default(); 4]);

    grid.options.effects.trails = 0.8;
    for i in 2..40 {
        state.advance(start + INTERVAL * i, &grid, BOUNDS);
    }
    let frame = grid.frame(&state, BOUNDS);
    assert!(frame.taps[0].phases[0] < frame.phases[0]);
    assert!(frame.taps[3].phases[0] < frame.taps[0].phases[0]);
    grid.options.effects.delay_ms = 80;
    assert!(grid.frame(&state, BOUNDS).taps[1].phases[0] > frame.taps[1].phases[0]);

    grid.revision += 1;
    state.advance(start + INTERVAL * 40, &grid, BOUNDS);
    let frame = grid.frame(&state, BOUNDS);
    assert!(frame.taps.iter().all(|tap| tap.phases == frame.phases));
    grid.options.effects = Default::default();
    state.advance(start + INTERVAL * 41, &grid, BOUNDS);
    assert_eq!(state.history.taps(180), [history::Sample::default(); 4]);
}

#[test]
fn fast_skips_keep_pixel_weights_normalized_and_release_old_images() {
    let mut grid = grid();
    let mut state = Motion::default();
    let start = Instant::now();
    let mut last = None;
    for frame in 0..96 {
        if frame < 36 && frame % 4 == 0 {
            let cover = image::Handle::from_rgba(1, 1, vec![frame as u8, 0, 225, 255]);
            last = Some(cover.id());
            grid.cover = Some(cover);
            grid.accent = Some(Color::from_rgb(0.0, frame as f32 / 64.0, 1.0));
        }
        grid.revision += 1;
        state.advance(start + INTERVAL * frame, &grid, BOUNDS);
        let frame = grid.frame(&state, BOUNDS);
        for channel in 0..2 {
            let weight: f32 = frame
                .layers
                .iter()
                .flatten()
                .map(|a| a.weight[channel])
                .sum();
            assert!((weight - 1.0).abs() < 0.00001);
        }
    }
    assert!(grid.slot.tint().is_none());
    let frame = grid.frame(&state, BOUNDS);
    let mut visible = frame.layers.iter().flatten();
    assert_eq!(visible.next().map(|a| a.cover.id()), last);
    assert!(visible.next().is_none());
    assert_eq!(frame.accent, grid.accent);
}

#[test]
fn a_fourth_cover_never_flashes_the_skipped_third_image() {
    let mut grid = grid();
    let mut state = Motion::default();
    let start = Instant::now();
    let mut skipped = None;
    for (ms, color) in [(0, 0), (100, 1), (300, 2), (350, 3)] {
        let cover = image::Handle::from_rgba(1, 1, vec![color, 0, 0, 255]);
        if color == 2 {
            skipped = Some(cover.id());
        }
        grid.cover = Some(cover);
        state.advance(start + Duration::from_millis(ms), &grid, BOUNDS);
    }
    for ms in (350..=1200).step_by(10) {
        state.advance(start + Duration::from_millis(ms), &grid, BOUNDS);
        for art in grid.frame(&state, BOUNDS).layers.iter().flatten() {
            if Some(art.cover.id()) == skipped {
                assert!(art.weight[0] < 0.05 && art.weight[1] < 0.05);
            }
        }
    }
    assert!(grid.slot.tint().is_none());
}

#[test]
fn a_disappearing_cover_follows_the_window_center_and_idle_controls() {
    let mut grid = grid();
    let mut state = Motion::default();
    let now = Instant::now();
    grid.cover = Some(image::Handle::from_rgba(1, 1, vec![255; 4]));
    grid.slot.set_side(300.0);
    grid.slot.begin_frame(BOUNDS, 1.0);
    state.advance(now, &grid, BOUNDS);
    grid.cover = None;
    grid.slot = album::Slot::default();
    let wide = Rectangle {
        width: 1400.0,
        ..BOUNDS
    };
    grid.slot.begin_frame(wide, 1.0);
    state.advance(now + INTERVAL, &grid, wide);
    let frame = grid.frame(&state, wide);
    assert_eq!(frame.album.center(), Point::new(700.0, 300.0));
    assert_eq!(frame.album.width, 300.0);
}

#[test]
fn redraws_keep_their_cadence_without_a_backlog_after_a_stall() {
    let mut state = Motion::default();
    let now = Instant::now();
    assert_eq!(state.deadline(now), now + INTERVAL);
    assert_eq!(state.deadline(now + INTERVAL / 2), now + INTERVAL);
    let late = now + INTERVAL * 4;
    assert_eq!(state.deadline(late), late);
    assert_eq!(state.deadline(late), late + INTERVAL);
}

#[test]
fn each_click_expands_and_fades_independently_for_600_ms() {
    let grid = grid();
    let mut state = Motion::default();
    let start = Instant::now();
    let draw = |state: &mut Motion, ms| {
        let now = start + Duration::from_millis(ms);
        let event = Event::Window(window::Event::RedrawRequested(now));
        grid.update(state, &event, BOUNDS, Cursor::Unavailable)
            .is_some()
    };
    let click = |state: &mut Motion, point| {
        let event = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
        grid.update(state, &event, BOUNDS, Cursor::Available(point))
            .is_some()
    };
    assert!(!click(&mut state, Point::ORIGIN));
    assert!(!draw(&mut state, 0));
    assert!(click(&mut state, Point::new(72.0, 148.0)));
    assert!(draw(&mut state, 10));
    assert!(click(&mut state, BOUNDS.center()));
    assert!(draw(&mut state, 210));
    let frame = grid.frame(&state, BOUNDS);
    assert_eq!(frame.count, 2);
    assert_eq!(frame.ripples[0][..2], [40.0, 100.0]);
    assert!((frame.ripples[0][2] - 60.0).abs() < 0.01);
    assert!((0.7..0.8).contains(&frame.ripples[0][3]));
    assert_eq!(frame.ripples[1], [400.0, 300.0, 0.0, 1.0]);
    assert!(draw(&mut state, 609));
    let [_, _, radius, gain] = state.ripples[0].uniform();
    assert!((179.0..180.0).contains(&radius));
    assert!((0.0..0.0001).contains(&gain));
    assert!(draw(&mut state, 610));
    assert_eq!(state.ripples.len(), 1);
    assert_eq!(state.ripples[0].uniform()[..2], [400.0, 300.0]);
    assert!(state.ripples[0].uniform()[3] < frame.ripples[0][3]);
    assert!(!draw(&mut state, 810));
    assert!(state.ripples.is_empty());
}

#[test]
fn compact_ripples_have_a_smaller_radius_with_the_same_fade() {
    let now = Instant::now();
    let bounds = Rectangle {
        width: 540.0,
        height: 154.0,
        ..BOUNDS
    };
    let mut state = Motion::default();
    state.drop_at(Point::new(120.0, 80.0));
    let ring = &mut state.ripples[0];
    assert!(ring.advance(now, bounds));
    assert!(ring.advance(now + Duration::from_millis(300), bounds));
    let [_, _, radius, gain] = ring.uniform();
    assert!((24.0..25.0).contains(&radius));
    assert!((gain - 0.5).abs() < 0.01);
    assert!(!ring.advance(now + Duration::from_millis(600), bounds));
}

#[test]
fn ninth_click_replaces_only_the_oldest_ring() {
    let mut state = Motion::default();
    for i in 1..=9 {
        state.drop_at(Point::new(10.0 * i as f32, 123.0));
    }
    let frame = grid().frame(&state, BOUNDS);
    assert_eq!(frame.count, 8);
    for (i, row) in frame.ripples.iter().enumerate() {
        assert_eq!(row[0], 10.0 * (i + 2) as f32);
    }
}

#[test]
fn louder_peaks_shorten_the_response_time_without_overshoot() {
    let responses = [0.0, 0.1, 0.4, 0.9]
        .map(|level| Response::from_audio([0.0, 0.0, 0.0, level]).easing(INTERVAL.as_secs_f32()));
    assert!(responses[0] > 0.0 && responses[3] < 1.0);
    assert!(responses.is_sorted_by(|a, b| a < b));
}

#[test]
fn speed_and_sensitivity_only_change_the_target_band() {
    let mut grid = grid();
    let mut state = Motion::default();
    let lines = &mut grid.options.effects.lines;
    lines[0].speed = 0.0;
    lines[1].sensitivity = 0.0;
    lines[2].speed = 2.0;
    state.listen(0.0, [0.8; 4]);
    state.move_lines(0.1, 1.0, lines);
    assert_eq!(state.phases[0], 0.0);
    assert!((state.phases[1] - 0.066).abs() < 0.00001);
    assert!(state.phases[2] > 0.8);
    assert!(state.bend[0] > 0.0 && state.bend[2] > 0.0);
    assert_eq!(state.bend[1], 0.0);
}

#[test]
fn sound_drives_individual_curves_but_never_creates_rings() {
    let mut grid = grid();
    grid.options.speed = 1.0;
    let now = Instant::now();
    for active in 0..4 {
        let mut state = Motion::default();
        state.advance(now, &grid, BOUNDS);
        let mut impulse = [0.0; 4];
        impulse[active] = 1.0;
        state.listen(0.0, impulse);
        state.advance(now + INTERVAL, &grid, BOUNDS);
        assert!(state.ripples.is_empty());
        assert!(state.audio[active] > 0.5 && state.audio[active] < 1.0);
        for (i, phase) in state.phases.iter().enumerate() {
            assert_eq!(*phase > 0.012, active == i || active == 3);
            assert_eq!(state.bend[i] > 0.0, active == i || active == 3);
        }
        grid.revision += 1;
        state.advance(now + INTERVAL * 2, &grid, BOUNDS);
        assert_eq!(state.audio, [0.0; 4]);
    }
}

#[cfg(feature = "desktop-test")]
#[tokio::test]
async fn artwork_preserves_highlights_and_lets_the_line_through_its_shadows() {
    use iced::advanced::{Renderer as _, renderer::Headless};
    use iced_renderer::wgpu::primitive::Renderer as _;

    let mut renderer = crate::app::ui::buttons::renderer().await;
    if renderer.name() != "wgpu" {
        return;
    }
    let bounds = Rectangle::with_size(iced::Size::new(448.0, 448.0));
    let mut render = |cover| {
        let mut grid = grid();
        grid.cover = cover;
        grid.accent = Some(Color::from_rgb(0.13, 0.52, 1.0));
        let mut frame = grid.frame(&Motion::default(), bounds);
        frame.audio = [0.9; 4];
        frame.album = bounds;
        renderer.reset(bounds);
        renderer.draw_primitive(bounds, pipeline::Layer(Some(frame)));
        let pixels =
            Headless::screenshot(&mut renderer, iced::Size::new(448, 448), 1.0, Color::BLACK);
        ::image::RgbaImage::from_raw(448, 448, pixels).unwrap()
    };
    let bare = render(None);
    // Four opaque stripes share one accent, one set of peaks and one exposure.
    let row = [
        [0, 0, 0, 255],
        [12, 12, 12, 255],
        [255, 32, 12, 255],
        [255; 4],
    ];
    let pixels = row.as_flattened().repeat(4);
    let art = render(Some(image::Handle::from_rgba(4, 4, pixels)));
    assert_stripe_contrast(&bare, &art);

    // The ink inside the white outline is identical to the surrounding field.
    let pink = [240, 16, 164, 255];
    let logo = ::image::RgbaImage::from_fn(64, 64, |x, y| {
        let edge = x.abs_diff(32).max(y.abs_diff(32));
        ::image::Rgba(if (10..=12).contains(&edge) {
            [255; 4]
        } else {
            pink
        })
    });
    let art = render(Some(image::Handle::from_rgba(64, 64, logo.into_raw())));
    let mut peaks = 0;
    for y in (59_u32..392).step_by(7) {
        for x in (59_u32..392).step_by(7) {
            let p = (x, y);
            if x.abs_diff(224) > 100 && bare[p][1] > 230 {
                assert!(art[p][1] > 190, "line blocked at {p:?}: {:?}", art[p]);
                peaks += 1;
            }
        }
    }
    assert!(peaks > 12);
    let center = art[(227, 227)];
    assert!(center[0] > 200 && center[1] < 80, "{center:?}");

    // At the same music peak, a small dark mark on a bright subject should
    // retain its contrast, while a broad shadow should let the peak through.
    let cells = (178..276).step_by(7);
    let peak = cells
        .clone()
        .flat_map(|x| cells.clone().map(move |y| (x, y)))
        .max_by_key(|&p| bare[p][1])
        .unwrap();
    assert!(bare[peak][1] > 210);
    let (cx, cy) = (peak.0 * 128 / 448, peak.1 * 128 / 448);
    let feature = |radius| {
        let art = ::image::RgbaImage::from_fn(128, 128, |x, y| {
            ::image::Rgba(if x.abs_diff(64).max(y.abs_diff(64)) > 34 {
                [255; 4]
            } else if x.abs_diff(cx).max(y.abs_diff(cy)) <= radius {
                [10, 10, 10, 255]
            } else {
                [255, 216, 193, 255]
            })
        });
        Some(image::Handle::from_rgba(128, 128, art.into_raw()))
    };
    assert!(render(feature(2))[peak][1] < 70);
    assert!(render(feature(18))[peak][1] > 200);
}

#[cfg(feature = "desktop-test")]
fn assert_stripe_contrast(bare: &::image::RgbaImage, art: &::image::RgbaImage) {
    // Sample the centers of the 7 px cells, excluding the feathered border.
    let centers = (59..392).step_by(7);
    let mut samples = [0; 4];
    let mut matched = [0; 4];
    for y in centers.clone() {
        for x in centers.clone() {
            let point = (x, y);
            let stripe = (x / 112) as usize;
            let light = bare[point][1];
            let [r, g, b, _] = art[point].0;
            let readable = match stripe {
                0 | 1 if light > 230 => g.abs_diff(light) < 16,
                2 if light > 230 => r > 220 && r.saturating_sub(g.max(b)) > 100,
                3 if light < 40 => r.min(g).min(b) > 170,
                _ => continue,
            };
            samples[stripe] += 1;
            matched[stripe] += usize::from(readable);
        }
    }
    assert!(samples.iter().all(|n| *n >= 8), "{samples:?}");
    assert_eq!(matched, samples, "black, charcoal, saturated red, white");
}
