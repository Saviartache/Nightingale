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
    let frame = grid.draw(&state, Cursor::Unavailable, BOUNDS);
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
    let frame = grid().draw(&state, Cursor::Unavailable, BOUNDS);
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
