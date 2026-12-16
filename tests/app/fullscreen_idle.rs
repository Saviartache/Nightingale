use super::*;
use iced::advanced::renderer::Headless;
use iced::window::RedrawRequest;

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
        assert_centered_dots(&idle);
    }
}

fn assert_centered_dots(frame: &image::RgbaImage) {
    let mut bounds = [frame.width(), frame.height(), 0, 0];
    let mut count = 0;
    for (x, y, px) in frame.enumerate_pixels() {
        if px[0] > 230 && px[1] < 120 && px[2] < 100 {
            bounds[0] = bounds[0].min(x);
            bounds[1] = bounds[1].min(y);
            bounds[2] = bounds[2].max(x);
            bounds[3] = bounds[3].max(y);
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
    assert!((20_000..90_000).contains(&count), "{count} {bounds:?}");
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
        let [(first, _), (idle, request), (awake, _)] = render::snapshots_with_mouse(
            &mut renderer,
            fullscreen::view(&model, 0.0),
            AREA,
            &fullscreen::THEME,
            1,
            [
                (0, cursor, None),
                (4000, cursor, None),
                (4100, cursor, movement),
            ],
        );
        assert_eq!(request, RedrawRequest::Wait);
        assert_eq!(idle == first, pinned);
        assert!(awake == first);
    }
}
