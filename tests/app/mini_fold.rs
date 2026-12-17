use super::*;
use crate::app::chrome::Panel;
use crate::app::ui;
use crate::platform::desktop::SUPER_MINI_SIZE;
use uikit::time::{Duration, Instant};

pub(super) fn advance(window: &mut chrome::Window, ms: u64) {
    let start = Instant::now();
    for now in [start, start + Duration::from_millis(ms)] {
        let _ = window.update(chrome::Action::PanelFrame(now));
    }
}

fn capture(
    renderer: &mut Renderer,
    model: &Model,
    window: &chrome::Window,
    size: Size,
) -> image::RgbaImage {
    let body = ui::frame(window, view(model, window));
    render::snapshot(
        renderer,
        body.into(),
        frame::outer(size),
        &uikit::Theme::Light,
        1,
    )
}

#[tokio::test]
async fn compact_player_retraces_the_same_frames_without_flashing() {
    let mut renderer = renderer().await;
    let (_temp, mut model) = model();
    let mut track = remote_track();
    track.title = "Title".into();
    track.artist = "Performer".into();
    model.artwork.set_test_preview(&track);
    model.player.queue.tracks = vec![track; 10];
    let (mut window, _) = opened(MINI_SIZE);
    let mut frames = Vec::new();
    let samples = [0, 20, 40, 100, 160, 180, 200];
    for closing in [true, false] {
        let _ = window.toggle_super_mini();
        let start = Instant::now();
        for ms in samples {
            let _ = window.update(chrome::Action::PanelFrame(
                start + Duration::from_millis(ms),
            ));
            let outer = window.compact_size().unwrap();
            let size = outer - frame::outer(Size::ZERO);
            if ms == 200 {
                assert_eq!(size, if closing { SUPER_MINI_SIZE } else { MINI_SIZE });
            }
            let _ = window.update(chrome::Action::Resized(outer));
            let shot = capture(&mut renderer, &model, &window, size);
            if closing {
                let center = shot.width() / 2;
                let mut rows = frame::INSET as u32..shot.height() - frame::INSET as u32;
                assert!(rows.all(|y| shot[(center, y)].0[3] == 255));
                frames.push(shot);
            } else {
                let expected = frames.pop().unwrap();
                assert_eq!(shot.dimensions(), expected.dimensions());
                assert!(shot == expected, "different pixels at {ms}ms");
            }
        }
    }
}

#[tokio::test]
async fn anchored_panels_reveal_the_same_bottom_half_when_opening_and_closing() {
    let mut renderer = renderer().await;
    let (_temp, mut model) = model();
    model.player.queue.tracks = vec![remote_track(); 10];
    let list = MINI_SIZE.height - MINI_HEAD - MINI_EQ;
    for (panel, height) in [(Panel::Queue, list), (Panel::Bands, MINI_EQ)] {
        let queue = panel == Panel::Queue;
        let hidden = (height / 2.0) as u32;
        let (mut window, _) = opened(MINI_SIZE);
        let area = Rectangle::with_size(Size::new(1920.0, 1080.0));
        let pos = Point::new(
            area.width - MINI_SIZE.width - frame::INSET - 8.0,
            area.height - MINI_SIZE.height - frame::INSET - 8.0,
        );
        let _ = window.update(chrome::Action::Measured(1, Some(pos), Some(area)));
        let before = capture(&mut renderer, &model, &window, MINI_SIZE);
        let _ = window.toggle_panel(panel);
        advance(&mut window, 100);
        let half = capture(&mut renderer, &model, &window, MINI_SIZE);
        let x = (frame::INSET + 50.0) as u32;
        let y = frame::INSET as u32 + hidden;
        assert_eq!(before[(x, y - 10)].0[3], 255);
        assert!(half[(x, y - 10)].0[3] < 128);
        assert_eq!(half[(x, y + 10)].0[3], 255);
        let _ = window.toggle_panel(panel);
        let reversed = capture(&mut renderer, &model, &window, MINI_SIZE);
        assert!(reversed[(x, y - 10)].0[3] < 128);
        assert_eq!(reversed[(x, y + 10)].0[3], 255);
        let _ = window.toggle_panel(panel);
        advance(&mut window, 300);
        let closed = Size::new(MINI_SIZE.width, MINI_SIZE.height - height);
        let _ = window.update(chrome::Action::Resized(frame::outer(closed)));
        let _ = window.toggle_panel(panel);
        advance(&mut window, 100);
        let middle = Size::new(MINI_SIZE.width, MINI_SIZE.height - height / 2.0);
        let _ = window.update(chrome::Action::Resized(frame::outer(middle)));
        let opening = capture(&mut renderer, &model, &window, middle);
        assert_eq!(opening[(x, y - hidden + 10)].0[3], 255);
        let top = frame::INSET + MINI_HEAD + if queue { MINI_EQ } else { 0.0 };
        let bottom = top + height;
        let rows = top as u32 + hidden + 1..bottom as u32 - 1;
        let left = frame::INSET as u32 + 10;
        for row in rows {
            for col in left..left + 300 {
                assert_eq!(
                    before[(col, row)],
                    half[(col, row)],
                    "queue={queue} x={col} y={row}"
                );
                assert_eq!(reversed[(col, row)], half[(col, row)]);
                assert_eq!(opening[(col, row - hidden)], half[(col, row)]);
            }
        }
    }
}

#[tokio::test]
async fn opening_equalizer_keeps_queue_still_until_the_window_grows() {
    let mut renderer = renderer().await;
    let (_temp, mut model) = model();
    model.player.queue.tracks = vec![remote_track(); 10];
    let (mut window, _) = opened(MINI_SIZE);
    let _ = window.toggle_panel(Panel::Bands);
    advance(&mut window, 200);
    let closed = Size::new(MINI_SIZE.width, MINI_SIZE.height - MINI_EQ);
    let _ = window.update(chrome::Action::Resized(frame::outer(closed)));
    let before = capture(&mut renderer, &model, &window, closed);
    let _ = window.toggle_panel(Panel::Bands);
    let top = (frame::INSET + MINI_HEAD) as u32;
    for ms in [50, 200] {
        advance(&mut window, ms);
        let waiting = capture(&mut renderer, &model, &window, closed);
        for y in top..top + 140 {
            for x in 20..300 {
                assert_eq!(waiting[(x, y)], before[(x, y)], "{ms}ms x={x} y={y}");
            }
        }
    }
}

#[tokio::test]
async fn closing_a_filtered_queue_keeps_its_contents_but_disables_clicks() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    let (mut window, area) = opened(MINI_SIZE);
    let mut track = remote_track();
    track.title = "Match".into();
    model.player.queue.tracks = vec![track; 12];
    let query = Msg::MiniAction(Action::Query("match".into()));
    let _ = model.mini_update(&mut window, query);
    let _ = model.mini_update(&mut window, Msg::MiniAction(Action::Queue));
    advance(&mut window, 100);
    assert_eq!(model.mini.search.as_deref(), Some("match"));
    let point = Point::new(64.0, MINI_HEAD + MINI_EQ + 32.0);
    let (_, captured, messages) = interact(
        &renderer,
        view(&model, &window),
        Target("folding track", Some(point)),
        Button::Left,
        area,
    );
    assert!(!captured && messages.is_empty());
}
