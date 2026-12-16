use super::*;
use crate::core::engine::{Control, Levels};
use std::f32::consts::TAU;

const RATE: u32 = 48_000;
const WINDOW: usize = RATE as usize / 200;

struct Audio {
    pcm: Pcm,
    commands: watch::Sender<Request>,
    levels: Levels,
    _audio: mpsc::Sender<Vec<f32>>,
    _feedback: mpsc::Receiver<Vec<f32>>,
}

fn audio(mono: impl Iterator<Item = f32>, speed: u16) -> Audio {
    let request = Request {
        speed,
        volume: 0.0,
        ..Default::default()
    };
    let levels = request.levels.clone();
    let (commands, requests) = watch::channel(request);
    let (recycle, feedback) = mpsc::channel(BLOCKS);
    let (audio, input) = mpsc::channel(BLOCKS);
    let pcm = Pcm::new(
        ChannelCount::new(2).unwrap(),
        SampleRate::new(RATE).unwrap(),
        requests,
        0,
        input,
        recycle,
        mono.flat_map(|v| [v, -v]).collect(),
    )
    .unwrap();
    assert_eq!(levels.sample(), [0.0; 4]);
    Audio {
        pcm,
        commands,
        levels,
        _audio: audio,
        _feedback: feedback,
    }
}

impl Audio {
    fn advance(&mut self, windows: usize) {
        let count = 2 * WINDOW * windows;
        for _ in 0..count {
            assert_eq!(self.pcm.next(), Some(0.0));
        }
    }
}

fn tone(hz: f32) -> impl Iterator<Item = f32> {
    (0..WINDOW * 32).map(move |i| 0.35 * (TAU * hz * i as f32 / RATE as f32).sin())
}

#[test]
fn muted_antiphase_stereo_reports_the_audible_band_after_resampling() {
    for (hz, speed, band) in [
        (60.0, 100, 0),
        (800.0, 100, 1),
        (10_000.0, 100, 2),
        (2_000.0, 50, 1),
        (2_000.0, 200, 2),
    ] {
        let mut audio = audio(tone(hz), speed);
        audio.advance(4);
        let _ = audio.levels.sample();
        audio.advance(4);
        let levels = audio.levels.sample();
        assert!(levels[band] > 0.45, "{hz} Hz, {speed}% {levels:?}");
        for (i, &value) in levels.iter().enumerate() {
            assert!((0.0..=1.0).contains(&value));
            assert!(
                i == band || value < levels[band],
                "{hz} Hz, {speed}% {levels:?}"
            );
        }
    }
}

#[test]
fn single_sample_impact_survives_silent_windows_then_releases() {
    let mut audio = audio(
        std::iter::once(1.0).chain(std::iter::repeat_n(0.0, 10 * WINDOW)),
        100,
    );
    audio.advance(4);
    let levels = audio.levels.sample();
    assert_eq!(levels[3], 1.0);
    assert!(levels[2] > 0.1);
    assert_eq!(audio.levels.sample(), [0.0; 4]);
    audio.advance(4);
    assert_eq!(audio.levels.sample(), [0.0; 4]);
}

#[test]
fn underruns_and_absent_readers_cannot_keep_old_peaks_alive() {
    let mut short = audio(tone(800.0).take(WINDOW), 100);
    short.advance(1);
    assert!(short.levels.sample()[1] > 0.5);
    short.advance(4);
    assert_eq!(short.levels.sample(), [0.0; 4]);

    let mut hidden = audio(tone(800.0), 100);
    hidden.advance(24);
    assert_eq!(hidden.levels.sample(), [0.0; 4]);
    hidden.advance(4);
    assert!(hidden.levels.sample()[1] > 0.5);
}

#[test]
fn end_of_stream_discards_unread_impacts() {
    let mut audio = audio(tone(800.0).take(WINDOW), 100);
    drop(audio._audio);
    assert_eq!(audio.pcm.by_ref().count(), WINDOW * 2);
    assert_eq!(audio.levels.sample(), [0.0; 4]);
}

#[test]
fn losing_the_audio_device_discards_peaks_without_waiting_for_eof() {
    let mut audio = audio(tone(800.0), 100);
    audio.advance(1);
    drop(audio.pcm);
    assert_eq!(audio.levels.sample(), [0.0; 4]);
}

#[test]
fn rapid_pause_and_resume_discard_a_partial_window_before_the_next_control_check() {
    let mut audio = audio(
        std::iter::once(1.0)
            .chain(std::iter::repeat_n(0.0, 2 * WINDOW - 1))
            .chain(tone(800.0)),
        100,
    );
    assert_eq!(audio.pcm.by_ref().take(WINDOW).count(), WINDOW);
    audio.commands.send_modify(|req| req.update(Control::Pause));
    audio
        .commands
        .send_modify(|req| req.update(Control::Resume));
    assert_eq!(audio.levels.sample(), [0.0; 4]);
    audio.advance(1);
    assert_eq!(audio.levels.sample(), [0.0; 4]);
    audio.advance(2);
    assert!(audio.levels.sample()[1] > 0.5);
}

#[test]
fn last_channel_is_audible_across_supported_rates_even_with_invalid_peers() {
    use crate::core::engine::meter::Meter;

    for (rate, channels) in [
        (8_000, MAX_CHANNELS),
        (11_025, 1),
        (44_100, 6),
        (384_000, 2),
    ] {
        let levels = Levels::default();
        let mut meter = Meter::new(levels.clone(), rate, channels);
        let _ = levels.sample();
        meter.refresh(false);
        for i in 0..4 * (rate / 200) {
            for _ in 1..channels {
                meter.push(f32::NAN);
            }
            meter.push(0.8 * (TAU * 1_000.0 * i as f32 / rate as f32).sin());
        }
        let [bass, mid, treble, attack] = levels.sample();
        assert!(mid > bass && mid > treble && attack == 1.0, "{rate} Hz");
    }
}

#[test]
fn playback_changes_discard_peaks_before_the_old_callback_can_finish() {
    for command in [Control::Seek(200), Control::Pause, Control::Stop] {
        let mut audio = audio(tone(60.0), 100);
        audio.advance(1);
        audio
            .commands
            .send_modify(|request| request.update(command));
        assert_eq!(audio.levels.sample(), [0.0; 4]);
        audio.advance(1);
        assert_eq!(audio.levels.sample(), [0.0; 4]);
        if command == Control::Pause {
            audio.advance(2);
            audio
                .commands
                .send_modify(|req| req.update(Control::Resume));
            let _ = audio.levels.sample();
            audio.advance(2);
            assert!(audio.levels.sample()[0] > 0.4);
        } else {
            assert_eq!(audio.pcm.next(), None);
        }
    }
}
