use super::*;

#[test]
fn rms_weights_samples_across_blocks_and_interleaved_channels() {
    let signal = Signal::default();
    signal.record(0, 0, 2048, 1000, &[1.0, -1.0, 1.0, -1.0, 1.0]);
    signal.record(0, 5, 2048, 1000, &[0.0, 0.0, 0.0, -0.25, 0.25, -0.25, 0.25]);
    let peaks = signal.peaks();
    assert_eq!(signal.version(), 2);
    assert_eq!(peaks[0], 1.0);
    assert_eq!(peaks[1], 0.5_f32.sqrt());
    assert_eq!(peaks[2], 0.5);
    assert!(peaks[3..].iter().all(|v| *v == 0.0));
}

#[test]
fn seeking_preserves_measured_audio_without_filling_gaps() {
    let signal = Signal::default();
    signal.record(0, 0, 1000, 1024, &[1.0, 1.0]);
    signal.record(768, 2, 1000, 1024, &[-0.25; 2]);
    signal.record(256, 0, 1000, 1024, &[0.0625; 2]);
    let mut expected = [0.0; BINS];
    expected[0] = 1.0;
    expected[385] = 0.5;
    expected[128] = 0.25;
    assert_eq!(signal.peaks(), expected);
}

#[test]
fn preview_and_live_samples_share_one_scale_and_preserve_unloaded_gaps() {
    let signal = Signal::default();
    signal.record(0, 0, 1000, 1024, &[1.0; 2]);
    signal.record(768, 2, 1000, 1024, &[-0.25; 2]);
    let mut expected = [0.0; BINS];
    expected[1] = 1.0;
    expected[385] = 0.5;
    assert_eq!(signal.peaks_with_prefix(&[0.0, 1.0]), expected);
    assert_eq!(signal.peaks()[0], 1.0);
}

#[test]
fn partial_last_bin_stops_at_the_end_even_with_fractional_boundaries() {
    let signal = Signal::default();
    signal.record(999, 44, 44_100, 1000, &[0.25, 1.0]);
    signal.record(500, 0, 44_100, 1000, &[-1.0]);
    let mut expected = [0.0; BINS];
    expected[BINS - 1] = 0.5;
    expected[BINS / 2] = 1.0;
    assert_eq!(signal.peaks(), expected);
}

#[test]
fn invalid_or_exhausted_ranges_do_not_publish_changes() {
    let signal = Signal::default();
    signal.record(0, 0, 1000, 0, &[1.0]);
    signal.record(0, 0, 0, 1000, &[1.0]);
    signal.record(0, 0, 1000, 1000, &[]);
    signal.record(0, 1000, 1000, 1000, &[1.0]);
    signal.record(u64::MAX, u64::MAX, u64::MAX, u64::MAX, &[1.0]);
    signal.record(0, u64::MAX, 48_000, 1000, &[1.0]);
    assert_eq!(signal.version(), 0);
    assert_eq!(signal.peaks(), [0.0; BINS]);
}

#[test]
fn silence_and_invalid_samples_cannot_poison_other_bins() {
    let signal = Signal::default();
    signal.record(0, 0, 512, 1000, &[0.0, f32::NAN, f32::INFINITY]);
    assert_eq!(signal.peaks(), [0.0; BINS]);
    signal.record(0, 3, 512, 1000, &[2.0, -0.25]);
    assert_eq!(&signal.peaks()[..5], &[0.0, 0.0, 0.0, 1.0, 0.5]);
    let mut input = [0.0, f32::NAN, f32::INFINITY, -1.0, 0.125, 0.5];
    normalize(&mut input);
    assert_eq!(input, [0.0, 0.0, 0.0, 0.0, 0.5, 1.0]);
}
