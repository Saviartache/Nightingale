use super::*;
use uikit::testing::renderer::Headless;
use uikit::window::RedrawRequest;

#[tokio::test]
async fn light_and_dark_artwork_follow_the_same_cells_as_the_uncovered_grid() {
    let mut renderer = renderer().await;
    if renderer.name() != "wgpu" {
        return;
    }
    let (_temp, mut model) = expanded();
    model.config.pixel_grid.speed = 3.0;
    let motion = |renderer: &mut Renderer, model: &Model| {
        let [(first, _), _, _, (next, _)] = render::snapshots(
            renderer,
            fullscreen::view(model, 0.0),
            AREA,
            &fullscreen::THEME,
            1,
            [0, 100, 200, 300].map(|ms| (ms, Cursor::Unavailable)),
        );
        move |point: (u32, u32)| i16::from(next[point][1]) - i16::from(first[point][1])
    };
    let grid = motion(&mut renderer, &model);
    for shade in [0, 255] {
        let track = model.player.queue.current().unwrap();
        model
            .artwork
            .set_test_color(track, [shade, shade, shade, 255]);
        let art = measure(&renderer, fullscreen::view(&model, 0.0), AREA).cover;
        let area = art.shrink(art.width * 0.15).snap().unwrap();
        let cover = motion(&mut renderer, &model);
        let mut rising = 0;
        let mut falling = 0;
        // The same frame has both brightening and fading dots inside the cover.
        for y in area.y..area.y + area.height {
            for x in area.x..area.x + area.width {
                let delta = grid((x, y));
                let change = cover((x, y));
                rising += usize::from(delta >= 40 && change >= 10);
                falling += usize::from(delta <= -40 && change <= -10);
            }
        }
        assert!(
            rising > 100 && falling > 100,
            "{shade}: {rising} / {falling}"
        );
    }
}

#[tokio::test]
async fn idle_centers_the_pixel_cover_and_hover_reveals_the_original() {
    let mut renderer = renderer().await;
    let (_temp, mut model) = expanded();
    model.config.pixel_grid.speed = 0.0;
    model
        .artwork
        .set_test_color(model.player.queue.current().unwrap(), [255, 32, 12, 255]);
    let panel = || fullscreen::view(&model, 0.0);
    let cover = measure(&renderer, panel(), AREA).cover;
    let position = cover.center();
    let hover = Cursor::Available(position);
    let movement = Some(Mouse::CursorMoved { position });
    let away = Cursor::Unavailable;
    let frames = render::snapshots_with_mouse(
        &mut renderer,
        panel(),
        AREA,
        &fullscreen::THEME,
        1,
        [
            (0, away, None),
            (3000, away, None),
            (3300, away, None),
            (3600, hover, movement),
            (3850, hover, None),
            (4000, away, Some(Mouse::CursorLeft)),
            (4250, away, None),
        ],
    );
    let [
        (base, _),
        (_, moving),
        (idle, wait),
        (_, wake),
        (real, _),
        _,
        (back, _),
    ] = frames;
    assert!(matches!(moving, RedrawRequest::At(_)));
    assert_eq!(wait, RedrawRequest::Wait);
    assert_eq!(wake, RedrawRequest::NextFrame);
    assert!(base == back);
    let center = (position.x as u32, position.y as u32);
    assert_eq!(real[center][0], 255);
    assert!(base[center][0] < 255);
    if renderer.name() == "wgpu" {
        let count = assert_centered_dots(&idle, cover.width);
        assert!((20_000..90_000).contains(&count), "{count}");
    }
}

fn assert_centered_dots(frame: &image::RgbaImage, side: f32) -> usize {
    let mut bounds = [frame.width(), frame.height(), 0, 0];
    let mut count = 0;
    for (x, y, px) in frame.enumerate_pixels() {
        // Locate the red artwork by chroma, since the brightest dots move with the lines.
        if px[0].saturating_sub(px[1].max(px[2])) > 125 {
            bounds[0] = bounds[0].min(x);
            bounds[1] = bounds[1].min(y);
            bounds[2] = bounds[2].max(x);
            bounds[3] = bounds[3].max(y);
        }
        if px[0] > 230 && px[1] < 120 && px[2] < 100 {
            count += 1;
        }
    }
    assert!(
        (bounds[0] + bounds[2]).abs_diff(frame.width()) < 8,
        "{bounds:?}"
    );
    assert!(
        (bounds[1] + bounds[3]).abs_diff(frame.height()) < 8,
        "{bounds:?}"
    );
    // The feathered edge and grid snapping can each trim the visible dot span.
    for span in [bounds[2] - bounds[0], bounds[3] - bounds[1]] {
        assert!(
            (side * 0.88 - 7.0..=side + 7.0).contains(&(span as f32)),
            "{side} {bounds:?}"
        );
    }
    count
}

#[tokio::test]
async fn resizing_while_idle_centers_the_current_layouts_cover_without_scaling_it() {
    use uikit::testing::Renderer as _;
    use uikit::time::{Duration, Instant};
    use uikit::{Color, window};

    let mut renderer = renderer().await;
    if renderer.name() != "wgpu" {
        return;
    }
    let (_temp, mut model) = expanded();
    model.config.pixel_grid.speed = 0.0;
    model
        .artwork
        .set_test_color(model.player.queue.current().unwrap(), [255, 32, 12, 255]);
    let mut panel = fullscreen::view(&model, 0.0);
    let mut tree = Tree::new(panel.as_widget());
    let widget = panel.as_widget_mut();
    let start = Instant::now();
    let narrow = Size::new(380.0, 154.0);
    for (ms, size) in [
        (0, AREA),
        (4000, Size::new(1280.0, 720.0)),
        (4100, Size::new(540.0, 980.0)),
        (4200, narrow),
        (4300, COMPACT),
    ] {
        let node = widget.layout(&mut tree, &renderer, &Limits::new(Size::ZERO, size));
        let layout = Layout::new(&node);
        let now = start + Duration::from_millis(ms);
        widget.update(
            &mut tree,
            &Event::Window(window::Event::RedrawRequested(now)),
            layout,
            Cursor::Unavailable,
            &renderer,
            &mut clipboard::Null,
            &mut Shell::new(&mut Vec::new()),
            &node.bounds(),
        );
        if ms == 0 {
            continue;
        }
        let mut active = AlbumLayout::default();
        widget.operate(&mut tree, layout, &renderer, &mut active);
        let side = if size == narrow {
            // No cover fits next to the controls at this width.
            size.height * 0.68
        } else {
            active.cover.width
        };
        renderer.reset(node.bounds());
        widget.draw(
            &tree,
            &mut renderer,
            &fullscreen::THEME,
            &Default::default(),
            layout,
            Cursor::Unavailable,
            &node.bounds(),
        );
        let pixels = Size::new(size.width as u32, size.height as u32);
        let rgba = Headless::screenshot(&mut renderer, pixels, 1.0, Color::TRANSPARENT);
        let frame = image::RgbaImage::from_raw(pixels.width, pixels.height, rgba).unwrap();
        assert_centered_dots(&frame, side);
    }
}

#[tokio::test]
async fn inactivity_hides_the_controls_until_movement_unless_the_queue_is_open() {
    let mut renderer = renderer().await;
    let (_temp, mut model) = expanded();
    model.config.pixel_grid.speed = 0.0;
    let position = Point::new(222.0, 150.0);
    let cursor = Cursor::Available(position);
    let movement = Some(Mouse::CursorMoved { position });
    for pinned in [false, true] {
        if pinned {
            let _ = model.update(Msg::Screen(Action::ToggleQueue));
        }
        let [
            (first, _),
            (out, _),
            (idle, request),
            (wake, _),
            (back, _),
            (awake, _),
        ] = render::snapshots_with_mouse(
            &mut renderer,
            fullscreen::view(&model, 0.0),
            AREA,
            &fullscreen::THEME,
            1,
            [
                (0, cursor, None),
                (3120, cursor, None),
                (4000, cursor, None),
                (4100, cursor, movement),
                (4220, cursor, None),
                (4400, cursor, None),
            ],
        );
        assert_eq!(request, RedrawRequest::Wait);
        assert_eq!(idle == first, pinned);
        assert!(awake == first);
        assert!(wake == idle);
        if pinned {
            assert!(out == first && back == first);
        } else if renderer.name() == "wgpu" {
            assert_partial_controls(&out, &first, &idle);
            assert_partial_controls(&back, &first, &idle);
            let active = line_center(&first);
            for (frame, offset) in [(&out, 30.0), (&idle, 60.0), (&back, 30.0)] {
                let shift = line_center(frame) - active;
                assert!(
                    (shift - offset).abs() < 8.0,
                    "expected {offset}px, got {shift}px"
                );
            }
        }
    }
}

// Measure the three lines together, excluding the controls and dim stationary dots.
fn line_center(frame: &image::RgbaImage) -> f64 {
    let mut total = 0;
    let mut moment = 0;
    let third = frame.width() / 3;
    for y in 90..frame.height() - 120 {
        let light: u64 = (0..third)
            .chain(frame.width() - third..frame.width())
            .map(|x| u64::from(frame[(x, y)][2].saturating_sub(45)))
            .sum();
        total += light;
        moment += light * u64::from(y);
    }
    moment as f64 / total as f64
}

fn assert_partial_controls(
    frame: &image::RgbaImage,
    visible: &image::RgbaImage,
    hidden: &image::RgbaImage,
) {
    for rows in [0..90, frame.height() - 172..frame.height()] {
        let mut partial = 0;
        for y in rows {
            for x in 0..frame.width() {
                let p = (x, y);
                let value = frame[p][1];
                if value > hidden[p][1].saturating_add(12)
                    && value < visible[p][1].saturating_sub(12)
                {
                    partial += 1;
                }
            }
        }
        assert!(partial > 100, "expected partially visible controls");
    }
}

#[tokio::test]
async fn moving_during_fade_reverses_the_controls_and_artwork_without_a_jump() {
    let mut renderer = renderer().await;
    let (_temp, mut model) = expanded();
    model.config.pixel_grid.speed = 0.0;
    model
        .artwork
        .set_test_preview(model.player.queue.current().unwrap());
    let position = Point::new(222.0, 150.0);
    let cursor = Cursor::Available(position);
    let [(first, _), (dim, _), (reverse, _), (awake, _)] = render::snapshots_with_mouse(
        &mut renderer,
        fullscreen::view(&model, 0.0),
        AREA,
        &fullscreen::THEME,
        1,
        [
            (0, cursor, None),
            (3120, cursor, None),
            (3120, cursor, Some(Mouse::CursorMoved { position })),
            (3400, cursor, None),
        ],
    );
    assert!(dim == reverse);
    assert!(first == awake);
    if renderer.name() == "wgpu" {
        assert!(first != dim);
    }
}
