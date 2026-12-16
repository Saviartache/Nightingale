use super::*;

fn sample(value: f32) -> Sample {
    Sample {
        phases: [value, -value, value * 2.0],
        bend: [0.0, value * 0.5, 1.0 - value],
        audio: [value, 1.0 - value, value * 0.25, 0.5],
    }
}

#[test]
fn empty_and_cleared_history_never_replay_the_previous_track() {
    let start = Instant::now();
    let mut history = History::default();
    assert_eq!(history.frames.capacity(), 0);
    assert_eq!(history.taps(60), [Sample::default(); 4]);
    history.record(start, sample(0.75));
    assert_eq!(history.taps(400), [sample(0.75); 4]);
    history.clear();
    assert_eq!(history.taps(60), [Sample::default(); 4]);
    history.record(start + Duration::from_secs(2), sample(0.25));
    assert_eq!(history.taps(60), [sample(0.25); 4]);
}

#[test]
fn irregular_frames_interpolate_the_recorded_curve_including_fractional_delays() {
    let start = Instant::now();
    let mut history = History::default();
    for (ms, value) in [(0, 0.0), (25, 0.25), (61, 1.0), (122, 0.0), (183, 0.5)] {
        history.record(start + Duration::from_millis(ms), sample(value));
    }
    assert_eq!(
        history.taps(61),
        [sample(0.25), sample(0.0), sample(1.0), sample(0.0)]
    );
    assert_eq!(
        history.taps(122),
        [sample(0.0), sample(1.0), sample(0.0), sample(0.0)]
    );
}

#[test]
fn rapid_redraws_preserve_the_longest_delay_and_use_the_latest_timestamp() {
    let start = Instant::now();
    let mut history = History::default();
    for ms in 0..=4003 {
        history.record(start + Duration::from_millis(ms), sample(ms as f32));
    }
    assert!(history.frames.len() <= CAPACITY);
    let times = history.taps(400).map(|s| s.phases[0]);
    assert_eq!(times, [3803.0, 3603.0, 3203.0, 2803.0]);
}

#[test]
fn a_repeated_timestamp_replaces_the_sample_without_a_zero_length_interval() {
    let start = Instant::now();
    let mut history = History::default();
    history.record(start, sample(0.0));
    history.record(start, sample(1.0));
    history.record(start + Duration::from_millis(60), sample(0.0));
    assert_eq!(history.taps(60)[0], sample(0.5));
    assert_eq!(history.taps(60)[1], sample(1.0));
}
