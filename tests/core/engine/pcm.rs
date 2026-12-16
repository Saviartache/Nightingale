use super::*;
use crate::core::equalizer::Curve;

#[cfg(feature = "desktop")]
#[path = "meter.rs"]
mod meter;

fn render_stereo(speed: u16, frames: &[f32]) -> Vec<f32> {
    let (commands, requests) = watch::channel(Request {
        volume: 1.0,
        speed,
        ..Request::default()
    });
    let (recycle, mut feedback) = mpsc::channel(BLOCKS);
    let (audio, input) = mpsc::channel(BLOCKS);
    let mut blocks = frames
        .chunks(2)
        .map(|chunk| chunk.iter().flat_map(|&x| [x, -x]).collect::<Vec<_>>());
    let first = blocks.next().unwrap();
    for block in blocks {
        audio.try_send(block).unwrap();
    }
    drop(audio);
    let source = Pcm::new(
        ChannelCount::new(2).unwrap(),
        SampleRate::new(8_000).unwrap(),
        requests,
        0,
        input,
        recycle,
        first,
    )
    .unwrap();
    let mut samples = Vec::new();
    for value in source.take(frames.len() * 4 + 1) {
        if samples.len() % 2 == 1 {
            assert_eq!(samples.last(), Some(&-value));
        }
        samples.push(value);
    }
    drop(commands);
    for chunk in frames.chunks(2) {
        assert_eq!(feedback.try_recv().unwrap().len(), chunk.len() * 2);
    }
    assert!(samples.len().is_multiple_of(2));
    samples.into_iter().step_by(2).collect()
}

#[test]
fn speed_interpolates_across_blocks_and_recycles_each_source_frame_once() {
    let frames = [0.0, 0.25, 0.5, 0.75, 1.0];
    for speed in 50..=200 {
        let output = render_stereo(speed, &frames);
        let length = (frames.len() * 100).div_ceil(usize::from(speed));
        assert_eq!(output.len(), length, "speed {speed}");
        for (i, sample) in output.iter().enumerate() {
            let expected = (0.25 * i as f32 * f32::from(speed) / 100.0).min(1.0);
            assert!((sample - expected).abs() < 1e-6, "speed {speed}, frame {i}");
        }
    }
}

#[test]
fn speed_changes_during_pause_apply_to_buffered_audio_on_resume() {
    let (commands, requests) = watch::channel(Request {
        volume: 1.0,
        ..Request::default()
    });
    let (recycle, _feedback) = mpsc::channel(BLOCKS);
    let (_audio, input) = mpsc::channel(BLOCKS);
    let mut source = Pcm::new(
        ChannelCount::new(1).unwrap(),
        SampleRate::new(8_000).unwrap(),
        requests,
        0,
        input,
        recycle,
        (0..256).map(|x| x as f32 / 256.0).collect(),
    )
    .unwrap();
    assert_eq!(source.by_ref().nth(79), Some(79.0 / 256.0));
    commands.send_modify(|req| req.paused = true);
    commands.send_modify(|req| req.speed = 200);
    assert!(source.by_ref().take(80).all(|x| x == 0.0));
    commands.send_modify(|req| req.paused = false);
    assert_eq!(source.next(), Some(80.0 / 256.0));
    assert_eq!(source.next(), Some(82.0 / 256.0));
}

#[test]
fn live_equalizer_edits_reach_already_buffered_audio_without_interrupting_it() {
    let current = Request {
        volume: 0.5,
        ..Request::default()
    };
    let (commands, requests) = watch::channel(current);
    let (recycle, _feedback) = mpsc::channel(BLOCKS);
    let (_audio, input) = mpsc::channel(BLOCKS);
    let mut source = Pcm::new(
        ChannelCount::new(2).unwrap(),
        SampleRate::new(8_000).unwrap(),
        requests,
        0,
        input,
        recycle,
        [0.5, -0.5].repeat(480),
    )
    .unwrap();
    let frame = |source: &mut Pcm| {
        let left = source.next().unwrap();
        assert_eq!(source.next(), Some(-left));
        left
    };
    assert_eq!(frame(&mut source), 0.25);
    commands.send_modify(|req| req.equalizer.preamp = Some(-6));
    let quiet = 0.25 * 10_f32.powf(-6.0 / 20.0);
    for _ in 0..160 {
        let value = frame(&mut source);
        assert!((quiet - 1e-6..=0.25).contains(&value));
    }
    assert!((frame(&mut source) - quiet).abs() < 1e-6);
    commands.send_modify(|req| req.equalizer = Curve::default());
    for _ in 0..160 {
        frame(&mut source);
    }
    assert_eq!(frame(&mut source), 0.25);
}

#[test]
fn callback_pauses_without_consuming_and_keeps_stereo_alignment_after_underrun() {
    let current = Request {
        volume: 0.5,
        paused: true,
        ..Request::default()
    };
    let (commands, requests) = watch::channel(current);
    let (recycle, mut feedback) = mpsc::channel(BLOCKS);
    let (audio, input) = mpsc::channel(BLOCKS);
    let mut source = Pcm::new(
        ChannelCount::new(2).unwrap(),
        SampleRate::new(8_000).unwrap(),
        requests,
        0,
        input,
        recycle,
        vec![1.0, -1.0],
    )
    .unwrap();
    assert!(source.by_ref().take(160).all(|s| s == 0.0));
    assert!(feedback.try_recv().is_err());
    commands.send_modify(|request| request.paused = false);
    assert_eq!(source.next(), Some(0.5));
    assert_eq!(source.next(), Some(-0.5));
    assert_eq!(source.next(), Some(0.0));
    assert_eq!(feedback.try_recv().unwrap(), vec![1.0, -1.0]);
    audio.try_send(vec![-0.5, 0.5]).unwrap();
    assert!(source.by_ref().take(79).all(|s| s == 0.0));
    assert_eq!(source.next(), Some(-0.25));
    assert_eq!(source.next(), Some(0.25));
    commands.send_modify(|state| state.revision += 1);
    assert!(source.take(161).count() < 161);
}
