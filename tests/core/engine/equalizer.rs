use super::*;
use std::f64::consts::TAU;

fn band(index: usize, gain: i8) -> Curve {
    let mut curve = Curve {
        preamp: Some(0),
        ..Curve::default()
    };
    curve.gains[index] = gain;
    curve
}

fn gain_db(curve: Curve, rate: u32, hz: u32) -> f64 {
    let mut eq = Equalizer::new(rate, 1, curve);
    let step = TAU * f64::from(hz) / f64::from(rate);
    let mut input = 0.0;
    let mut output = 0.0;
    for frame in 0..rate + rate / 4 {
        let sample = (0.05 * (step * f64::from(frame)).sin()) as f32;
        let filtered = eq.process(sample, 1.0);
        if frame >= rate / 4 {
            input += f64::from(sample).powi(2);
            output += f64::from(filtered).powi(2);
        }
    }
    10.0 * (output / input).log10()
}

#[test]
fn each_band_hits_its_center_gain_and_preserves_distant_frequencies() {
    for (index, hz) in FREQUENCIES.into_iter().enumerate() {
        let gain = if index % 2 == 0 { 9 } else { -9 };
        let measured = gain_db(band(index, gain), 48_000, hz);
        assert!(
            (measured - f64::from(gain)).abs() < 0.02,
            "{hz} Hz: {measured} dB"
        );
    }
    assert!(gain_db(band(5, 6), 48_000, 125).abs() < 0.1);
    assert!((gain_db(band(0, 12), 384_000, 31) - 12.0).abs() < 0.02);
}

#[test]
fn flat_and_unsupported_bands_preserve_the_original_volume_path_exactly() {
    let mut eq = Equalizer::new(8_000, 1, Curve::default());
    for curve in [Curve::default(), band(7, 12), band(8, -12), band(9, 6)] {
        eq.update(curve);
        for sample in [-2.0_f32, -0.0, 0.0, 0.27, 0.5, 1.7] {
            assert_eq!(eq.process(sample, 0.7).to_bits(), (sample * 0.7).to_bits());
        }
    }
}

#[test]
fn automatic_gain_ignores_frequencies_above_nyquist() {
    let mut settings = crate::core::equalizer::Equalizer::default();
    settings.set_band(9, 12);
    let mut eq = Equalizer::new(22_050, 1, settings.output());
    assert_eq!(eq.process(0.25, 1.0), 0.25);
    settings.set_preamp(Some(-12));
    let mut manual = Equalizer::new(22_050, 1, settings.output());
    assert!((manual.process(0.25, 1.0) - 0.25 * 10_f32.powf(-0.6)).abs() < 1e-6);
}

#[test]
fn peak_protection_respects_master_volume_and_mute() {
    let curve = Curve {
        preamp: Some(12),
        ..Curve::default()
    };
    let mut eq = Equalizer::new(44_100, 1, curve);
    let expected = 0.25 * 10_f32.powf(12.0 / 20.0);
    assert!((eq.process(1.0, 0.25) - expected).abs() < 1e-6);
    assert_eq!(eq.process(1.0, 1.0), 1.0);
    assert_eq!(eq.process(-1.0, 1.0), -1.0);
    assert_eq!(eq.process(1.0, 0.0), 0.0);
}

#[test]
fn interleaved_channels_have_independent_filter_history() {
    let mut eq = Equalizer::new(48_000, 8, band(5, 12));
    for frame in 0..1024 {
        for channel in 0..8 {
            let impulse = if frame == 0 && channel == 6 { 0.2 } else { 0.0 };
            let sample = eq.process(impulse, 1.0);
            if channel != 6 {
                assert_eq!(sample, 0.0);
            } else if frame == 1 {
                assert!(sample.abs() > 0.001);
            }
        }
    }
}

#[test]
fn changes_ramp_in_sync_and_return_to_bypass_without_stale_audio() {
    let mut eq = Equalizer::new(48_000, 2, Curve::default());
    let curve = Curve {
        preamp: Some(-12),
        ..band(5, 9)
    };
    let mut previous = 0.25;
    for next in [curve, Curve::default()] {
        eq.update(next);
        for _ in 0..480 {
            let left = eq.process(0.25, 1.0);
            let right = eq.process(0.25, 1.0);
            assert_eq!(left, right);
            assert!((left - previous).abs() < 0.005);
            previous = left;
        }
        let expected = 0.25 * 10_f32.powf(f32::from(next.level(Some(48_000))) / 20.0);
        assert!((previous - expected).abs() < 0.001);
    }
    assert_eq!(eq.process(0.25, 1.0), 0.25);
    assert_eq!(eq.process(0.25, 1.0), 0.25);
    eq.update(curve);
    for _ in 0..1024 {
        assert_eq!(eq.process(0.0, 1.0), 0.0);
    }
}

#[test]
fn sustained_stereo_playback_keeps_all_bands_finite_and_bounded() {
    use std::{hint::black_box, time::Instant};

    let active = Curve {
        gains: [6, 5, 2, -2, -3, 1, 2, 4, 3, 2],
        preamp: Some(-6),
    };
    let samples: [f32; 960] = std::array::from_fn(|i| (i % 96) as f32 / 96.0 - 0.5);
    let blocks = if cfg!(debug_assertions) { 10 } else { 6_000 };
    for (name, curve) in [("bypass", Curve::default()), ("ten bands", active)] {
        let mut eq = Equalizer::new(48_000, 2, black_box(curve));
        let mut energy = 0.0;
        let mut peak = 0.0_f32;
        let start = Instant::now();
        for _ in 0..blocks {
            for &sample in black_box(&samples) {
                let output = eq.process(sample, 0.8);
                peak = peak.max(output.abs());
                energy += f64::from(output).powi(2);
            }
        }
        let elapsed = start.elapsed();
        eprintln!(
            "{name}, 48 kHz stereo, {} ms PCM in {elapsed:?}",
            blocks * 10
        );
        assert!(energy > 0.0 && energy.is_finite() && peak <= 1.0);
    }
}
