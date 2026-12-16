use super::*;
use uikit::testing::renderer::Headless;
use uikit::window::RedrawRequest;

#[path = "fullscreen_transition.rs"]
mod transition;

#[tokio::test]
async fn artwork_tints_both_the_grid_and_the_timeline_until_the_track_changes() {
    let mut renderer = renderer().await;
    let (_temp, mut model) = expanded();
    model.player.position = 60_000;
    model.player.duration = 90_000;
    let mut render = |model: &Model| {
        let panel = fullscreen::view(model, 0.0);
        render::snapshot(&mut renderer, panel, AREA, &fullscreen::THEME, 1)
    };
    let blue = render(&model);
    model
        .artwork
        .set_test_color(model.player.queue.current().unwrap(), [235, 50, 20, 255]);
    let warm = render(&model);
    model.player.queue.index = 1;
    let restored = render(&model);
    let balance = |frame: &image::RgbaImage, x, y, width, height| {
        image::imageops::crop_imm(frame, x, y, width, height)
            .to_image()
            .pixels()
            .map(|px| i32::from(px[0]) - i32::from(px[2]))
            .sum::<i32>()
    };
    for (x, y, width, height) in [(140, 721, 300, 24), (10, 170, 140, 280)] {
        if y == 170 && renderer.name() != "wgpu" {
            continue;
        }
        let sample = |frame| balance(frame, x, y, width, height);
        assert!(sample(&blue) < 0 && sample(&warm) > 0, "region {x},{y}");
        assert_eq!(sample(&restored), sample(&blue));
    }
}

#[tokio::test]
async fn animation_reaches_both_edges_but_never_paints_over_the_cover() {
    let mut renderer = renderer().await;
    let (_temp, mut model) = expanded();
    model
        .artwork
        .set_test_preview(model.player.queue.current().unwrap());
    let panel = || fullscreen::view(&model, 0.0);
    let cover = measure(&renderer, panel(), AREA).cover;
    let hover = Cursor::Available(cover.center());
    let [_, (first, redraw), (next, _)] = render::snapshots(
        &mut renderer,
        panel(),
        AREA,
        &fullscreen::THEME,
        1,
        [(0, hover), (200, hover), (300, hover)],
    );
    assert!(matches!(redraw, RedrawRequest::At(_)));
    let center = (cover.center_x() as u32, cover.center_y() as u32);
    assert_eq!(first[center][0], 255);
    assert_eq!(first[center], next[center]);
    if renderer.name() == "wgpu" {
        let mut sides = [0; 2];
        for (x, y, pixel) in first.enumerate_pixels() {
            if pixel != next.get_pixel(x, y) && (x < 128 || x >= first.width() - 128) {
                sides[usize::from(x >= 128)] += 1;
            }
        }
        assert!(sides.iter().all(|n| *n > 500), "{sides:?}");
    }
}

#[tokio::test]
async fn tracks_without_artwork_leave_the_lines_visible_and_the_artist_clickable() {
    let renderer = renderer().await;
    let (_temp, model) = expanded();
    for area in [
        AREA,
        Size::new(768.0, 570.0),
        Size::new(490.0, 690.0),
        COMPACT,
    ] {
        let layout = measure(&renderer, fullscreen::view(&model, 0.0), area);
        assert!(
            layout.cover.width <= 44.0,
            "unexpected placeholder {area:?}"
        );
        assert!(layout.title.y < layout.artist.y);
        if area.width >= 720.0 {
            assert!((layout.title.center_x() - area.width * 0.5).abs() < 1.0);
            assert!((layout.artist.center_x() - area.width * 0.5).abs() < 1.0);
        }
        let (_, captured, messages) = interact(
            &renderer,
            fullscreen::view(&model, 0.0),
            Target("Исполнитель", None),
            Button::Left,
            area,
        );
        assert!(captured && matches!(messages.as_slice(), [Msg::FindArtist(_)]));
    }
}

#[tokio::test]
async fn moving_the_pointer_over_the_background_never_lights_pixels() {
    let mut renderer = renderer().await;
    let (_temp, mut model) = expanded();
    model.config.pixel_grid.speed = 0.0;
    let point = Point::new(133.0, 305.0);
    let [(base, request), (hovered, hover), (rest, _)] = render::snapshots(
        &mut renderer,
        fullscreen::view(&model, 0.0),
        AREA,
        &fullscreen::THEME,
        1,
        [
            (0, Cursor::Unavailable),
            (100, Cursor::Available(point)),
            (200, Cursor::Unavailable),
        ],
    );
    assert!(matches!(request, RedrawRequest::At(_)));
    assert_eq!(request, hover);
    assert!(base == hovered && base == rest);
}

#[tokio::test]
async fn one_click_sends_a_small_fading_ring_across_a_static_grid() {
    let mut renderer = renderer().await;
    let (_temp, mut model) = expanded();
    model.config.pixel_grid.speed = 0.0;
    let cursor = Cursor::Available(Point::new(135.0, 200.0));
    let frames = render::snapshots_with_mouse(
        &mut renderer,
        fullscreen::view(&model, 0.0),
        Size::new(768.0, 570.0),
        &fullscreen::THEME,
        1,
        [
            (0, Cursor::Unavailable, None),
            (0, cursor, Some(Mouse::ButtonPressed(Button::Left))),
            (200, cursor, Some(Mouse::ButtonReleased(Button::Left))),
            (400, Cursor::Unavailable, None),
            (550, Cursor::Unavailable, None),
            (600, Cursor::Unavailable, None),
        ],
    );
    let [
        (base, idle),
        (_, press),
        (near, first),
        (far, next),
        (fading, last),
        (rest, end),
    ] = frames;
    assert!(matches!(idle, RedrawRequest::At(_)));
    assert_eq!(press, RedrawRequest::NextFrame);
    for request in [first, next, last] {
        assert!(matches!(request, RedrawRequest::At(_)));
    }
    assert!(matches!(end, RedrawRequest::At(_)));
    assert!(base == rest);
    if renderer.name() == "wgpu" {
        assert_ripple_radii(&base, &near, &far, &fading);
    }
}

fn assert_ripple_radii(
    base: &image::RgbaImage,
    near: &image::RgbaImage,
    far: &image::RgbaImage,
    fading: &image::RgbaImage,
) {
    // Search one cell around each point, allowing for the pitch of the grid.
    let peak = |frame: &image::RgbaImage, x: u32, y: u32| {
        (x - 6..=x + 6)
            .flat_map(|x| (y - 6..=y + 6).map(move |y| (x, y)))
            .map(|p| frame[p][2].saturating_sub(base[p][2]))
            .max()
            .unwrap()
    };
    for (x, y) in [(75, 200), (195, 200), (135, 140), (135, 260), (171, 248)] {
        assert!(
            peak(near, x, y) > 32 && peak(far, x, y) == 0,
            "60 px at {x},{y}"
        );
    }
    for (x, y) in [(255, 200), (135, 320), (207, 296)] {
        assert!(
            peak(far, x, y) > 24 && peak(near, x, y) == 0,
            "120 px at {x},{y}"
        );
    }
    assert!(peak(far, 255, 320) <= 1);
    assert!((1..24).contains(&peak(fading, 300, 200)));
}

#[tokio::test]
async fn intersecting_crests_reinforce_and_a_trailing_trough_weakens_the_same_pixel() {
    let mut renderer = renderer().await;
    let (_temp, mut model) = expanded();
    model.config.pixel_grid.speed = 0.0;
    let press = Some(Mouse::ButtonPressed(Button::Left));
    let left = Cursor::Available(Point::new(261.5, 113.5));
    let right = Cursor::Available(Point::new(501.5, 113.5));
    // At 400 ms both crests reach the same cell. A 54 ms head start puts
    // the first ring's trough there instead, 16 logical pixels behind it.
    let mut brightness = |lead, first| {
        let [_, _, (frame, request)] = render::snapshots_with_mouse(
            &mut renderer,
            fullscreen::view(&model, 0.0),
            Size::new(770.0, 570.0),
            &fullscreen::THEME,
            1,
            [
                (0, left, first),
                (lead, right, press),
                (lead + 400, Cursor::Unavailable, None),
            ],
        );
        assert!(matches!(request, RedrawRequest::At(_)));
        (378..=385)
            .flat_map(|x| (110..=117).map(move |y| (x, y)))
            .map(|pixel| frame[pixel][1])
            .max()
            .unwrap()
    };
    let single = brightness(0, None);
    let combined = brightness(0, press);
    let opposed = brightness(54, press);
    if renderer.name() == "wgpu" {
        assert!(
            combined > single && single > opposed,
            "{combined} {single} {opposed}"
        );
    }
}
