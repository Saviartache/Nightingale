use super::*;
use image::GenericImageView;
use uikit::testing::Renderer as _;
use uikit::time::{Duration, Instant};
use uikit::{Color, window};

const RED: [u8; 4] = [255, 24, 12, 255];
const BLUE: [u8; 4] = [12, 24, 255, 255];

#[tokio::test]
async fn cover_cells_and_grid_change_together_even_when_a_transition_is_reversed() {
    let mut renderer = renderer().await;
    if renderer.name() != "wgpu" {
        return;
    }
    let (_temp, mut model) = expanded();
    model.config.pixel_grid.speed = 0.0;
    model.player.position = 60_000;
    model.player.duration = 90_000;
    for (track, color) in model.player.queue.tracks.iter().zip([RED, BLUE]) {
        model.artwork.set_test_color(track, color);
    }
    let mut frame = frames(&mut renderer);
    let red = frame(&model, 0);
    model.player.queue.index = 1;
    let start = frame(&model, 100);
    let middle = frame(&model, 425);
    let blue = frame(&model, 1200);
    start.assert_close(&red);
    assert!(start.animating && middle.animating && !blue.animating);
    assert!(red.tint.iter().all(|v| *v > 10.0), "{red:?}");
    assert!(blue.tint.iter().all(|v| *v < -10.0), "{blue:?}");
    assert!(red.timeline > 0 && blue.timeline < 0);
    assert!(start.timeline > middle.timeline && middle.timeline > blue.timeline);
    middle.assert_between(&red, &blue);
    assert!(middle.dots.iter().all(|n| *n > 30), "{middle:?}");

    model.player.queue.index = 0;
    frame(&model, 1300).assert_close(&blue);
    let partial = frame(&model, 1625);
    partial.assert_between(&red, &blue);
    model.player.queue.index = 1;
    frame(&model, 1625).assert_close(&partial);
    frame(&model, 2725).assert_close(&blue);
}

#[tokio::test]
async fn missing_artwork_fades_back_to_the_uncovered_grid() {
    let mut renderer = renderer().await;
    if renderer.name() != "wgpu" {
        return;
    }
    let (_temp, mut model) = expanded();
    model.config.pixel_grid.speed = 0.0;
    model
        .artwork
        .set_test_color(model.player.queue.current().unwrap(), RED);
    let mut frame = frames(&mut renderer);
    model.player.queue.index = 1;
    let plain = frame(&model, 0);
    model.player.queue.index = 0;
    frame(&model, 100).assert_close(&plain);
    let red = frame(&model, 1200);
    model.player.queue.index = 1;
    frame(&model, 1300).assert_close(&red);
    frame(&model, 1625).assert_between(&red, &plain);
    frame(&model, 2400).assert_close(&plain);
}

#[tokio::test]
async fn late_preview_and_rapid_skips_continue_from_the_displayed_colors() {
    let mut renderer = renderer().await;
    if renderer.name() != "wgpu" {
        return;
    }
    let (_temp, mut model) = expanded();
    model.config.pixel_grid.speed = 0.0;
    let mut frame = frames(&mut renderer);
    model
        .artwork
        .set_test_color(model.player.queue.current().unwrap(), RED);
    let red = frame(&model, 0);
    model.player.queue.index = 1;
    frame(&model, 100);
    frame(&model, 185).assert_close(&red);
    let fading = frame(&model, 500);
    model
        .artwork
        .set_test_color(model.player.queue.current().unwrap(), BLUE);
    frame(&model, 500).assert_close(&fading);
    let loading = frame(&model, 560);
    assert!(
        loading.tint[0] <= fading.tint[0] + 1.0,
        "{fading:?} -> {loading:?}"
    );
    let blending = frame(&model, 790);
    model
        .artwork
        .set_test_color(model.player.queue.current().unwrap(), [30, 255, 65, 255]);
    frame(&model, 790).assert_close(&blending);
    frame(&model, 840).assert_close(&blending);
    model.player.queue.index = 0;
    frame(&model, 850);
    let end = frame(&model, 1700);
    end.assert_close(&red);
    assert!(!end.animating);
}

#[derive(Debug)]
struct Sample {
    tint: [f32; 2],
    dots: [usize; 3],
    animating: bool,
    timeline: i32,
}

impl Sample {
    fn read(image: &image::RgbaImage, animating: bool) -> Self {
        let mut dots = [0; 3];
        // Compare equal patches inside the cover and on the unobstructed left side.
        let tint = [480, 24].map(|left| {
            let mut balance = 0;
            for y in 210..390 {
                for x in left..left + 180 {
                    let [r, _, b, _] = image[(x, y)].0;
                    let delta = i32::from(r) - i32::from(b);
                    balance += delta;
                    if left == 480 && r.saturating_add(b) > 140 {
                        match delta {
                            36.. => dots[0] += 1,
                            -35..=35 => dots[1] += 1,
                            _ => dots[2] += 1,
                        }
                    }
                }
            }
            balance as f32 / (180.0 * 180.0)
        });
        Self {
            tint,
            dots,
            animating,
            timeline: image::imageops::crop_imm(image, 140, 721, 300, 24)
                .pixels()
                .map(|(_, _, px)| i32::from(px[0]) - i32::from(px[2]))
                .sum(),
        }
    }

    fn assert_close(&self, before: &Self) {
        for (now, old) in self.tint.into_iter().zip(before.tint) {
            assert!((now - old).abs() < 7.0, "{before:?} -> {self:?}");
        }
    }

    fn assert_between(&self, red: &Self, blue: &Self) {
        for (i, tint) in self.tint.into_iter().enumerate() {
            let fraction = (red.tint[i] - tint) / (red.tint[i] - blue.tint[i]);
            assert!(
                (0.1..0.9).contains(&fraction),
                "{red:?} -> {self:?} -> {blue:?}"
            );
        }
    }
}

// Keep Iced's widget state alive as the player rebuilds its view for each track.
fn frames(renderer: &mut Renderer) -> impl FnMut(&Model, u64) -> Sample + '_ {
    let mut tree = Tree::empty();
    let start = Instant::now();
    move |model, ms| {
        let mut panel = fullscreen::view(model, 0.0);
        tree.diff(panel.as_widget());
        let widget = panel.as_widget_mut();
        let node = widget.layout(&mut tree, renderer, &Limits::new(Size::ZERO, AREA));
        let now = start + Duration::from_millis(ms);
        let mut messages = Vec::new();
        let mut shell = Shell::new(&mut messages);
        widget.update(
            &mut tree,
            &Event::Window(window::Event::RedrawRequested(now)),
            Layout::new(&node),
            Cursor::Unavailable,
            renderer,
            &mut clipboard::Null,
            &mut shell,
            &node.bounds(),
        );
        renderer.reset(node.bounds());
        widget.draw(
            &tree,
            renderer,
            &fullscreen::THEME,
            &Default::default(),
            Layout::new(&node),
            Cursor::Unavailable,
            &node.bounds(),
        );
        let size = Size::new(AREA.width as u32, AREA.height as u32);
        let pixels = Headless::screenshot(renderer, size, 1.0, Color::TRANSPARENT);
        let image = image::RgbaImage::from_raw(size.width, size.height, pixels).unwrap();
        let animating =
            shell.redraw_request() < RedrawRequest::At(now + Duration::from_millis(100));
        Sample::read(&image, animating)
    }
}
